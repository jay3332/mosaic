//! Input methods and dead keys on X11, through XIM.
//!
//! Xlib does the work: it talks to a server such as ibus or fcitx when `XMODIFIERS` names one, and otherwise composes accents itself. It takes
//! some time to start, so that happens when the first text field gets the focus and after the window is on the screen.

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_int, c_ulong, c_void};
use std::ops::Range;

use super::connection::Connection;
use super::ffi::*;
use crate::event::Ime;

/// What the callbacks of Xlib write to. It has a fixed address as long as they may be called.
#[derive(Default)]
struct Shared {
    preedit: RefCell<Preedit>,
}

#[derive(Default)]
struct Preedit {
    chars: Vec<char>,
    feedback: Vec<c_ulong>,
    caret: usize,
    changed: bool,
    /// The server is gone and everything of it was freed.
    lost: bool,
    /// A server has started.
    found: bool,
}

/// An input context for one window.
struct Context {
    window: Window,
    context: Xic,
    /// The server shows something that belongs next to the caret: its suggestions, or the composition, too, as fcitx does unless it is told
    /// otherwise.
    has_spot: bool,
}

pub(super) struct InputMethod {
    im: Xim,
    /// Xlib composes accents itself, because no server is there although one is configured.
    fallback: bool,
    contexts: Vec<Context>,
    shared: Box<Shared>,
    /// The window with a text field, and the point below its caret in device pixels.
    focus: Option<(Window, XPoint)>,
    tried: bool,
}

impl InputMethod {
    pub(super) fn new() -> Self {
        Self {
            im: std::ptr::null_mut(),
            fallback: false,
            contexts: Vec::new(),
            shared: Box::default(),
            focus: None,
            tried: false,
        }
    }

    /// Whether `window` has a text field.
    pub(super) fn has_field(&self, window: Window) -> bool {
        self.focus.as_ref().is_some_and(|f| f.0 == window)
    }

    /// The context that keys of this window go through.
    pub(super) fn context(&self, window: Window) -> Option<Xic> {
        if !self.has_field(window) {
            return None;
        }
        self.contexts
            .iter()
            .find(|c| c.window == window)
            .map(|c| c.context)
    }

    /// Whether [`update`](Self::update) has something to do.
    pub(super) fn needs_update(&self) -> bool {
        let state = self.shared.preedit.borrow();
        state.lost || state.found || (self.focus.is_some() && !self.tried)
    }

    /// Starts or restarts the input method.
    pub(super) fn update(&mut self, c: &Connection) {
        let (lost, found) = {
            let mut state = self.shared.preedit.borrow_mut();
            (
                std::mem::take(&mut state.lost),
                std::mem::take(&mut state.found),
            )
        };
        if lost {
            // Xlib has freed them.
            self.im = std::ptr::null_mut();
            self.contexts.clear();
            self.tried = false;
        }
        if found && self.fallback {
            self.close(c);
        }
        if self.tried || self.focus.is_none() {
            return;
        }
        self.tried = true;
        self.open(c);
        if let Some((window, spot)) = self.focus.take() {
            self.set_field(c, window, Some(spot));
        }
    }

    fn open(&mut self, c: &Connection) {
        let client: *mut c_char = std::ptr::from_ref::<Shared>(&self.shared).cast_mut().cast();
        let null = std::ptr::null_mut();
        // SAFETY: the calls follow the documentation of Xlib. `client` points to the boxed state, which outlives the input method: it is
        // closed, or reported as destroyed, before the box is freed.
        unsafe {
            set_locale();
            (c.x.XSetLocaleModifiers)(c"".as_ptr());
            self.im = (c.x.XOpenIM)(c.display, null, null.cast(), null.cast());
            self.fallback = false;
            if self.im.is_null() {
                (c.x.XSetLocaleModifiers)(c"@im=none".as_ptr());
                self.im = (c.x.XOpenIM)(c.display, null, null.cast(), null.cast());
                self.fallback = std::env::var("XMODIFIERS")
                    .is_ok_and(|m| m.contains("@im=") && !m.contains("@im=none"));
                if self.fallback {
                    // The server may start later than we did.
                    (c.x.XSetLocaleModifiers)(c"".as_ptr());
                    (c.x.XRegisterIMInstantiateCallback)(
                        c.display,
                        null,
                        null.cast(),
                        null.cast(),
                        on_found,
                        client,
                    );
                }
            }
            if !self.im.is_null() {
                let mut destroyed = XIMCallback {
                    client_data: client,
                    callback: on_destroyed as *const c_void,
                };
                (c.x.XSetIMValues)(
                    self.im,
                    c"destroyCallback".as_ptr(),
                    &raw mut destroyed,
                    std::ptr::null_mut::<c_void>(),
                );
            }
        }
    }

    fn create_context(&mut self, c: &Connection, window: Window) -> Option<&Context> {
        if self.im.is_null() {
            return None;
        }
        let client: *mut c_char = std::ptr::from_ref::<Shared>(&self.shared).cast_mut().cast();
        let null = std::ptr::null_mut::<c_void>();
        // SAFETY: as in `open`. The variable arguments are names and values of the types that the documentation gives, ended by a null
        // pointer. Xlib copies the callbacks.
        unsafe {
            let mut styles: *mut XIMStyles = std::ptr::null_mut();
            (c.x.XGetIMValues)(self.im, c"queryInputStyle".as_ptr(), &raw mut styles, null);
            if styles.is_null() {
                return None;
            }
            let known =
                std::slice::from_raw_parts((*styles).styles, usize::from((*styles).count)).to_vec();
            (c.x.XFree)(styles.cast());
            let style = [
                XIMPreeditCallbacks | XIMStatusNothing,
                XIMPreeditCallbacks | XIMStatusNone,
                XIMPreeditNothing | XIMStatusNothing,
                XIMPreeditNone | XIMStatusNone,
            ]
            .into_iter()
            .find(|style| known.contains(style))?;
            let in_place = style & XIMPreeditCallbacks != 0;
            let callback = |f: *const c_void| XIMCallback {
                client_data: client,
                callback: f,
            };
            let mut start = callback(on_start as *const c_void);
            let mut done = callback(on_done as *const c_void);
            let mut draw = callback(on_draw as *const c_void);
            let mut caret = callback(on_caret as *const c_void);
            let context = if in_place {
                let list = (c.x.XVaCreateNestedList)(
                    0,
                    c"preeditStartCallback".as_ptr(),
                    &raw mut start,
                    c"preeditDoneCallback".as_ptr(),
                    &raw mut done,
                    c"preeditDrawCallback".as_ptr(),
                    &raw mut draw,
                    c"preeditCaretCallback".as_ptr(),
                    &raw mut caret,
                    null,
                );
                let context = (c.x.XCreateIC)(
                    self.im,
                    c"inputStyle".as_ptr(),
                    style,
                    c"clientWindow".as_ptr(),
                    window,
                    c"focusWindow".as_ptr(),
                    window,
                    c"preeditAttributes".as_ptr(),
                    list,
                    null,
                );
                (c.x.XFree)(list);
                context
            } else {
                (c.x.XCreateIC)(
                    self.im,
                    c"inputStyle".as_ptr(),
                    style,
                    c"clientWindow".as_ptr(),
                    window,
                    c"focusWindow".as_ptr(),
                    window,
                    null,
                )
            };
            if context.is_null() {
                return None;
            }
            self.contexts.push(Context {
                window,
                context,
                has_spot: style & XIMPreeditNone == 0,
            });
        }
        self.contexts.last()
    }

    /// The text field with the focus changed.
    pub(super) fn set_field(&mut self, c: &Connection, window: Window, spot: Option<XPoint>) {
        let Some(mut spot) = spot else {
            if self.has_field(window) {
                self.focus = None;
                if let Some(context) = self.contexts.iter().find(|x| x.window == window) {
                    // SAFETY: the context exists. The text it returns is ours to free.
                    unsafe {
                        let rest = (c.x.Xutf8ResetIC)(context.context);
                        if !rest.is_null() {
                            (c.x.XFree)(rest.cast());
                        }
                        (c.x.XUnsetICFocus)(context.context);
                    }
                }
                // Whoever took the focus away has dropped the composition.
                *self.shared.preedit.borrow_mut() = Preedit::default();
            }
            return;
        };
        let is_new = !self.has_field(window);
        self.focus = Some((window, spot));
        if self.im.is_null() {
            return;
        }
        let context = match self.contexts.iter().position(|x| x.window == window) {
            Some(i) => &self.contexts[i],
            None => match self.create_context(c, window) {
                Some(context) => context,
                None => return,
            },
        };
        // SAFETY: the context exists, and Xlib copies the point.
        unsafe {
            if is_new {
                (c.x.XSetICFocus)(context.context);
            }
            if context.has_spot {
                let null = std::ptr::null_mut::<c_void>();
                let list =
                    (c.x.XVaCreateNestedList)(0, c"spotLocation".as_ptr(), &raw mut spot, null);
                (c.x.XSetICValues)(context.context, c"preeditAttributes".as_ptr(), list, null);
                (c.x.XFree)(list);
            }
        }
    }

    /// The window got or lost the keyboard focus.
    pub(super) fn window_focus(&self, c: &Connection, window: Window, focused: bool) {
        if let Some(context) = self.context(window) {
            // SAFETY: the context exists.
            unsafe {
                if focused {
                    (c.x.XSetICFocus)(context);
                } else {
                    (c.x.XUnsetICFocus)(context);
                }
            }
        }
    }

    pub(super) fn window_closed(&mut self, c: &Connection, window: Window) {
        if self.has_field(window) {
            self.focus = None;
        }
        if let Some(i) = self.contexts.iter().position(|x| x.window == window) {
            // SAFETY: the context exists and is forgotten.
            unsafe { (c.x.XDestroyIC)(self.contexts.swap_remove(i).context) };
        }
    }

    fn close(&mut self, c: &Connection) {
        // SAFETY: the contexts and the input method exist and are forgotten. The callback was registered with the same arguments.
        unsafe {
            for context in self.contexts.drain(..) {
                (c.x.XDestroyIC)(context.context);
            }
            if !self.im.is_null() {
                (c.x.XCloseIM)(self.im);
                self.im = std::ptr::null_mut();
            }
            if self.fallback {
                self.fallback = false;
                let client: *mut c_char =
                    std::ptr::from_ref::<Shared>(&self.shared).cast_mut().cast();
                let null = std::ptr::null_mut();
                (c.x.XUnregisterIMInstantiateCallback)(
                    c.display,
                    null,
                    null.cast(),
                    null.cast(),
                    on_found,
                    client,
                );
            }
        }
        self.tried = false;
    }

    /// The composition, if it changed.
    pub(super) fn take_preedit(&self) -> Option<Ime> {
        let mut state = self.shared.preedit.borrow_mut();
        if !std::mem::take(&mut state.changed) {
            return None;
        }
        Some(state.event())
    }

    /// The text that a key types with the input method: the string and whether there is a key symbol.
    pub(super) fn look_up(c: &Connection, context: Xic, event: &mut XKeyEvent) -> (String, KeySym) {
        let mut buffer = vec![0u8; 64];
        loop {
            let (mut sym, mut status) = (0, 0);
            // SAFETY: the length is that of the buffer, and the results are written to valid places.
            let n = unsafe {
                (c.x.Xutf8LookupString)(
                    context,
                    event,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as c_int,
                    &raw mut sym,
                    &raw mut status,
                )
            };
            if status == XBufferOverflow && n as usize > buffer.len() {
                buffer.resize(n as usize, 0);
                continue;
            }
            let has_text = status == XLookupChars || status == XLookupBoth;
            buffer.truncate(if has_text { n.max(0) as usize } else { 0 });
            return (String::from_utf8_lossy(&buffer).into_owned(), sym);
        }
    }
}

impl InputMethod {
    /// Before the connection is closed.
    pub(super) fn finish(&mut self, c: &Connection) {
        self.focus = None;
        self.close(c);
        self.tried = true;
    }
}

impl Preedit {
    fn event(&self) -> Ime {
        let text: String = self.chars.iter().collect();
        let byte = |i: usize| {
            self.chars
                .iter()
                .take(i)
                .map(|c| c.len_utf8())
                .sum::<usize>()
        };
        let selected = |f: &c_ulong| f & (XIMReverse | XIMHighlight) != 0;
        let cursor: Range<usize> = match self.feedback.iter().position(selected) {
            Some(start) => {
                let n = self.feedback[start..]
                    .iter()
                    .take_while(|f| selected(f))
                    .count();
                byte(start)..byte(start + n)
            }
            None => byte(self.caret)..byte(self.caret),
        };
        Ime::Preedit {
            replace: None,
            cursor: (!text.is_empty()).then_some(cursor),
            text,
        }
    }

    fn replace(&mut self, first: usize, len: usize, text: &[char], feedback: &[c_ulong]) {
        let first = first.min(self.chars.len());
        let end = (first + len).min(self.chars.len());
        self.chars.splice(first..end, text.iter().copied());
        self.feedback.splice(first..end, feedback.iter().copied());
        self.changed = true;
    }
}

/// Xlib needs the user's locale to find the rules for accents, and one with UTF-8 to pass on all characters.
///
/// # Safety
/// No other thread may be reading the C locale. Rust code doesn't.
unsafe fn set_locale() {
    for name in [c"", c"C.UTF-8", c"en_US.UTF-8"] {
        // SAFETY: as promised by the caller. The result is a C string or null.
        unsafe {
            let result = libc::setlocale(libc::LC_CTYPE, name.as_ptr());
            if !result.is_null() && CStr::from_ptr(libc::nl_langinfo(libc::CODESET)) == c"UTF-8" {
                return;
            }
        }
    }
}

/// # Safety
/// `client` must be the pointer given when the callback was registered.
unsafe fn state<'a>(client: *mut c_char) -> &'a RefCell<Preedit> {
    // SAFETY: it points to the boxed `Shared` of the input method, and nobody has an exclusive reference to that.
    unsafe { &(*client.cast::<Shared>().cast_const()).preedit }
}

unsafe extern "C" fn on_found(_: *mut Display, client: *mut c_char, _: *mut c_char) {
    // SAFETY: Xlib passes what was registered.
    unsafe { state(client) }.borrow_mut().found = true;
}

unsafe extern "C" fn on_destroyed(_: Xim, client: *mut c_char, _: *mut c_char) {
    // SAFETY: Xlib passes what was registered.
    let mut state = unsafe { state(client) }.borrow_mut();
    let was_composing = !state.chars.is_empty();
    *state = Preedit {
        lost: true,
        changed: was_composing,
        ..Preedit::default()
    };
}

unsafe extern "C" fn on_start(_: Xic, client: *mut c_char, _: *mut c_char) -> c_int {
    // SAFETY: Xlib passes what was registered.
    let mut state = unsafe { state(client) }.borrow_mut();
    state.chars.clear();
    state.feedback.clear();
    state.caret = 0;
    // No limit for the length.
    -1
}

unsafe extern "C" fn on_done(_: Xic, client: *mut c_char, _: *mut c_char) {
    // SAFETY: Xlib passes what was registered.
    let mut state = unsafe { state(client) }.borrow_mut();
    state.changed |= !state.chars.is_empty();
    state.chars.clear();
    state.feedback.clear();
    state.caret = 0;
}

unsafe extern "C" fn on_draw(_: Xic, client: *mut c_char, call: *mut XIMPreeditDrawCallbackStruct) {
    if call.is_null() {
        return;
    }
    // SAFETY: Xlib passes what was registered and a valid description. The text has as many characters as its length says, or ends with a zero.
    unsafe {
        let mut state = state(client).borrow_mut();
        let call = &*call;
        let (mut chars, mut feedback) = (Vec::new(), Vec::new());
        if let Some(text) = call.text.as_ref() {
            let len = usize::from(text.length);
            if !text.string.is_null() {
                if text.encoding_is_wchar != 0 {
                    let wide = std::slice::from_raw_parts(text.string.cast::<u32>(), len);
                    chars.extend(
                        wide.iter()
                            .map(|&w| char::from_u32(w).unwrap_or('\u{fffd}')),
                    );
                } else {
                    chars.extend(
                        CStr::from_ptr(text.string)
                            .to_string_lossy()
                            .chars()
                            .take(len),
                    );
                }
            }
            if !text.feedback.is_null() {
                feedback.extend_from_slice(std::slice::from_raw_parts(text.feedback, len));
            }
            if text.string.is_null() {
                // Only the marking changed.
                let first = call.chg_first.max(0) as usize;
                for (slot, f) in state.feedback.iter_mut().skip(first).zip(&feedback) {
                    *slot = *f;
                }
                state.changed = true;
                return;
            }
            feedback.resize(chars.len(), 0);
        }
        state.replace(
            call.chg_first.max(0) as usize,
            call.chg_length.max(0) as usize,
            &chars,
            &feedback,
        );
        state.caret = (call.caret.max(0) as usize).min(state.chars.len());
    }
}

unsafe extern "C" fn on_caret(
    _: Xic,
    client: *mut c_char,
    call: *mut XIMPreeditCaretCallbackStruct,
) {
    const FORWARD: c_int = 0;
    const BACKWARD: c_int = 1;
    const ABSOLUTE: c_int = 10;
    if call.is_null() {
        return;
    }
    // SAFETY: Xlib passes what was registered and a valid description, which takes the new position back.
    unsafe {
        let mut state = state(client).borrow_mut();
        let end = state.chars.len();
        state.caret = match (*call).direction {
            FORWARD => (state.caret + 1).min(end),
            BACKWARD => state.caret.saturating_sub(1),
            ABSOLUTE => ((*call).position.max(0) as usize).min(end),
            _ => state.caret,
        };
        (*call).position = state.caret as c_int;
        state.changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compositions_are_edited_in_characters_and_reported_in_bytes() {
        let mut p = Preedit::default();
        p.replace(0, 0, &['に', 'h'], &[0, 0]);
        p.caret = 2;
        assert_eq!(
            p.event(),
            Ime::Preedit {
                replace: None,
                text: "にh".into(),
                cursor: Some(4..4)
            }
        );
        // The "h" becomes "ほ", then the first part is marked.
        p.replace(1, 1, &['ほ'], &[0]);
        p.feedback = vec![XIMReverse, 0];
        assert_eq!(
            p.event(),
            Ime::Preedit {
                replace: None,
                text: "にほ".into(),
                cursor: Some(0..3)
            }
        );
        // Positions outside are cut, and nothing left means the end.
        p.replace(1, 99, &[], &[]);
        p.replace(0, 1, &[], &[]);
        assert_eq!(
            p.event(),
            Ime::Preedit {
                replace: None,
                text: String::new(),
                cursor: None
            }
        );
    }
}
