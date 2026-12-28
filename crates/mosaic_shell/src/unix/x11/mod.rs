//! Windows on X11.
//!
//! Xlib is used because its input method support is what works with every desktop, and because GPU libraries want its connection. It is loaded at run
//! time. Pictures go through shared memory, one per window: the next frame waits until the server has copied the last one.

mod connection;
mod data;
#[allow(missing_docs)]
mod ffi;
mod im;
mod input;
mod vsync;
mod window;

use std::ffi::{c_int, c_long, c_ulong};
use std::rc::Rc;

use raw_window_handle::{RawDisplayHandle, RawWindowHandle, XlibDisplayHandle, XlibWindowHandle};

use super::exchange::{Copied, Done, TypesDone};
use super::{Canvas, Common, Desktop, Place, Settings};
use crate::event::{Appearance, Event, Notice, RequestId, WindowState};
use crate::geometry::{Damage, Metrics, Point, Size};
use crate::options::{
    Cursor, Dialog, Edge, Options, Presentation, TextInput, WindowId, WindowOptions,
};
use crate::shell::{Backend, Error, RawWindow, Waker};
use connection::Connection;
use ffi::*;
use window::XWindow;

pub(super) struct X11 {
    common: Common,
    windows: Vec<XWindow>,
    im: im::InputMethod,
    data: data::Data,
    input: input::Input,
    present: Option<Rc<vsync::Present>>,
    cursors: Vec<(Cursor, XID)>,
    scale: f32,
    /// The time of the last key or button, which the server wants to see with requests.
    time: Time,
    /// The first window is on the screen.
    shown: bool,
    // Last, because the others use it until they are dropped.
    c: Connection,
}

impl X11 {
    pub(super) fn connect(options: Options) -> Result<Self, Error> {
        let c = Connection::open()?;
        // SAFETY: the connection is open.
        unsafe {
            // Holding a key then sends presses without releases in between.
            (c.x.XkbSetDetectableAutoRepeat)(c.display, 1, std::ptr::null_mut());
            (c.x.XSelectInput)(c.display, c.root, PropertyChangeMask);
            if let Some((xi, _)) = &c.input {
                let mut bits = [0u8; 2];
                bits[XI_HierarchyChanged as usize / 8] |= 1 << (XI_HierarchyChanged % 8);
                let mut mask = XIEventMask {
                    deviceid: XIAllDevices,
                    mask_len: 2,
                    mask: bits.as_mut_ptr(),
                };
                (xi.XISelectEvents)(c.display, c.root, &raw mut mask, 1);
            }
        }
        Ok(Self {
            common: Common::new(options, Settings::new(true))?,
            windows: Vec::new(),
            im: im::InputMethod::new(),
            data: data::Data::new(&c),
            input: input::Input::default(),
            present: vsync::Present::load(&c),
            cursors: Vec::new(),
            scale: c.scale(),
            time: 0,
            shown: false,
            c,
        })
    }

    fn window(&self, id: WindowId) -> Option<&XWindow> {
        self.windows.iter().find(|w| w.id == id)
    }

    fn window_mut(&mut self, id: WindowId) -> Option<&mut XWindow> {
        self.windows.iter_mut().find(|w| w.id == id)
    }

    fn handle(&mut self, event: &mut XEvent) {
        // SAFETY: every event starts with its type, which says what the rest is.
        let kind = unsafe { event.type_ };
        if kind == self.c.shm_event && self.c.shm.get() {
            // SAFETY: the number of the extension's event.
            let segment = unsafe { event.shm.shmseg };
            for w in &mut self.windows {
                if let Some(buffer) = &mut w.buffer
                    && buffer.segment == Some(segment)
                {
                    buffer.busy = false;
                }
            }
            return;
        }
        // SAFETY: in each arm the type of the event says which field of the union is valid.
        unsafe {
            match kind {
                GenericEvent => return self.handle_input(&mut event.cookie),
                MappingNotify => {
                    (self.c.x.XRefreshKeyboardMapping)(std::ptr::from_mut(event).cast());
                    return;
                }
                SelectionClear => return self.data.on_clear(event.selection.selection),
                SelectionRequest => return self.data.on_request(&self.c, &event.selection_request),
                SelectionNotify => {
                    let queue = &mut self.common.queue;
                    return self.data.on_selection(&self.c, &event.selection, queue);
                }
                PropertyNotify if event.property.any.window == self.c.root => {
                    if event.property.atom == XA_RESOURCE_MANAGER {
                        self.update_scale();
                    }
                    return;
                }
                _ => {}
            }
            let window = event.any.window;
            let Some(i) = self.windows.iter().position(|w| w.window == window) else {
                if kind == PropertyNotify {
                    self.data
                        .on_property(&self.c, &event.property, &mut self.common.queue);
                }
                return;
            };
            self.handle_window(i, kind, event);
        }
    }

    /// # Safety
    /// `event` must be of the type `kind` and for the window at `i`.
    unsafe fn handle_window(&mut self, i: usize, kind: c_int, event: &mut XEvent) {
        let (c, w) = (&self.c, &mut self.windows[i]);
        let id = w.id;
        // SAFETY: in each arm the type of the event says which field of the union is valid.
        unsafe {
            match kind {
                KeyPress | KeyRelease => {
                    let context = self.im.context(w.window);
                    let queue = &mut self.common.queue;
                    self.input.on_key(c, event.key, context, &mut |event| {
                        queue.push_back(super::Item::Event(id, event));
                    });
                    self.time = event.key.time;
                }
                ButtonPress | ButtonRelease | MotionNotify | EnterNotify | LeaveNotify => {
                    let queue = &mut self.common.queue;
                    self.input
                        .on_core_event(&event.key, w.metrics.scale, &mut |event| {
                            queue.push_back(super::Item::Event(id, event));
                        });
                    if kind == ButtonPress {
                        self.time = event.key.time;
                    }
                }
                FocusIn | FocusOut => {
                    // Not when somebody grabs the keyboard for a moment, nor when only the pointer moved.
                    let e = &event.focus;
                    if e.mode == 1 || e.mode == 2 || e.detail >= 5 {
                        return;
                    }
                    let focused = kind == FocusIn;
                    if w.focused == focused {
                        return;
                    }
                    w.focused = focused;
                    self.im.window_focus(c, w.window, focused);
                    let queue = &mut self.common.queue;
                    if !focused {
                        self.input.focus_lost(&mut |event| {
                            queue.push_back(super::Item::Event(id, event));
                        });
                    }
                    self.common.event(id, Event::Focus(focused));
                }
                Expose => {
                    let e = event.expose;
                    w.mapped = true;
                    if w.buffer.as_ref().is_some_and(|b| b.content.is_some()) {
                        let area = crate::PxRect::new(e.x, e.y, e.width, e.height);
                        w.show(c, &Damage::rect(area));
                    } else {
                        w.wants_frame = true;
                        w.urgent = true;
                    }
                }
                MapNotify => {
                    w.mapped = true;
                    self.update_state(i);
                }
                UnmapNotify => {
                    w.mapped = false;
                    self.update_state(i);
                }
                ConfigureNotify => self.configured(i, &event.configure),
                PropertyNotify => {
                    let atom = event.property.atom;
                    if atom == c.atoms.NET_WM_STATE || atom == c.atoms.WM_STATE {
                        self.update_state(i);
                    }
                }
                ClientMessage => self.handle_message(i, &event.client),
                DestroyNotify => {
                    // Somebody else destroyed it.
                    let w = self.windows.remove(i);
                    self.im.window_closed(&self.c, w.window);
                }
                _ => {}
            }
        }
    }

    fn handle_input(&mut self, cookie: &mut XGenericEventCookie) {
        let Some((_, opcode)) = &self.c.input else {
            return;
        };
        if cookie.extension != *opcode {
            return;
        }
        // SAFETY: the data belongs to the event type of XInput, is valid until it is freed at the end, and starts with the fields of
        // `XIDeviceEvent` or `XIEnterEvent`.
        unsafe {
            if (self.c.x.XGetEventData)(self.c.display, cookie) == 0 {
                return;
            }
            match cookie.evtype {
                XI_DeviceChanged | XI_HierarchyChanged => self.input.forget_devices(),
                XI_Enter | XI_Leave => {
                    let e = &*cookie.data.cast::<XIEnterEvent>();
                    if let Some(w) = self.windows.iter().find(|w| w.window == e.event) {
                        let queue = &mut self.common.queue;
                        self.input.on_crossing(e, w.metrics.scale, &mut |event| {
                            queue.push_back(super::Item::Event(w.id, event));
                        });
                    }
                }
                _ => {
                    let e = &*cookie.data.cast::<XIDeviceEvent>();
                    if let XI_ButtonPress | XI_TouchBegin | XI_TouchEnd = e.evtype {
                        self.time = e.time;
                    }
                    if let Some(w) = self.windows.iter().find(|w| w.window == e.event) {
                        let queue = &mut self.common.queue;
                        self.input
                            .on_device_event(&self.c, e, w.metrics.scale, &mut |event| {
                                queue.push_back(super::Item::Event(w.id, event));
                            });
                    }
                }
            }
            (self.c.x.XFreeEventData)(self.c.display, cookie);
        }
    }

    fn handle_message(&mut self, i: usize, e: &XClientMessageEvent) {
        let (c, w) = (&self.c, &mut self.windows[i]);
        let a = &c.atoms;
        if e.message_type == a.WM_PROTOCOLS {
            let protocol = e.data[0] as Atom;
            if protocol == a.WM_DELETE_WINDOW {
                self.common.event(w.id, Event::CloseRequested);
            } else if protocol == a.NET_WM_PING {
                // Sent back as it came: the program is alive.
                c.ask_manager(c.root, a.WM_PROTOCOLS, e.data);
            } else if protocol == a.NET_WM_SYNC_REQUEST {
                w.resize = Some(XSyncValue {
                    lo: e.data[2] as u32,
                    hi: e.data[3] as i32,
                });
                w.wants_frame = true;
                w.urgent = true;
            }
            return;
        }
        let (window, scale, id) = (w.window, w.metrics.scale, w.id);
        let translate = |x: i32, y: i32| {
            let (x, y) = translate(c, c.root, window, x, y);
            Point::new(x as f32 / scale, y as f32 / scale)
        };
        self.data
            .on_drag_message(c, id, e, translate, &mut self.common.queue);
    }

    fn configured(&mut self, i: usize, e: &XConfigureEvent) {
        let (c, w) = (&self.c, &mut self.windows[i]);
        let (width, height) = (e.width.max(1) as u32, e.height.max(1) as u32);
        // Only events from the window manager tell the position on the screen; the server's tells the one in the title bar's window.
        let position = if e.any.send_event != 0 {
            (e.x, e.y)
        } else {
            translate(c, w.window, c.root, 0, 0)
        };
        let scale = w.metrics.scale;
        if w.position.replace(position) != Some(position) {
            let logical = Point::new(position.0 as f32 / scale, position.1 as f32 / scale);
            self.common.event(w.id, Event::Moved(logical));
        }
        if (width, height) != (w.metrics.width, w.metrics.height) {
            w.metrics = Metrics::from_pixels(width, height, scale);
            w.wants_frame = true;
            w.urgent = true;
            // Many may arrive at once; the last one counts.
            let id = w.id;
            self.common.queue.retain(
                |item| !matches!(item, super::Item::Event(w, Event::Resized(_)) if *w == id),
            );
            self.common.event(id, Event::Resized(w.metrics));
        }
    }

    fn update_state(&mut self, i: usize) {
        let (c, w) = (&self.c, &mut self.windows[i]);
        let before = state(w);
        let states = c.property_longs(w.window, c.atoms.NET_WM_STATE);
        let has = |atom| states.contains(&atom);
        // Before it is mapped the property is what we asked for.
        w.maximized =
            has(c.atoms.NET_WM_STATE_MAXIMIZED_HORZ) && has(c.atoms.NET_WM_STATE_MAXIMIZED_VERT);
        w.fullscreen = has(c.atoms.NET_WM_STATE_FULLSCREEN);
        const ICONIC: c_ulong = 3;
        let iconic = c.property_longs(w.window, c.atoms.WM_STATE).first() == Some(&ICONIC);
        w.minimized = iconic || has(c.atoms.NET_WM_STATE_HIDDEN);
        let after = state(w);
        if before != after {
            if before.hidden && !after.hidden {
                w.wants_frame = true;
                w.urgent = true;
            }
            self.common.event(w.id, Event::State(after));
        }
    }

    fn update_scale(&mut self) {
        let scale = self.c.scale();
        if scale == self.scale {
            return;
        }
        self.scale = scale;
        for i in 0..self.windows.len() {
            let (c, w) = (&self.c, &mut self.windows[i]);
            let size = w.metrics.size;
            w.metrics = Metrics::from_pixels(w.metrics.width, w.metrics.height, scale);
            w.wants_frame = true;
            let event = Event::Resized(w.metrics);
            w.set_limits(c);
            let id = w.id;
            self.common.event(id, event);
            if !self.windows[i].maximized && !self.windows[i].fullscreen {
                // The same size for the user, with other pixels.
                self.set_size(id, size);
            }
        }
    }

    fn change_state(&self, id: WindowId, on: bool, states: [Atom; 2]) {
        if let Some(w) = self.window(id) {
            let data = [
                c_long::from(on),
                states[0] as c_long,
                states[1] as c_long,
                1,
                0,
            ];
            self.c
                .ask_manager(w.window, self.c.atoms.NET_WM_STATE, data);
        }
    }

    /// Hands the pointer that is held down to the window manager. Directions are those of `_NET_WM_MOVERESIZE`.
    fn hand_over_pointer(&mut self, id: WindowId, direction: c_long) {
        let Some(window) = self.window(id).map(|w| w.window) else {
            return;
        };
        let Some(pointer) = self.input.release_pointer() else {
            return;
        };
        let c = &self.c;
        let (mut x, mut y, mut a, mut b, mut mask) = (0, 0, 0, 0, 0);
        let (mut root, mut child) = (0, 0);
        // SAFETY: the window exists and the results are written to valid places.
        unsafe {
            (c.x.XQueryPointer)(
                c.display,
                c.root,
                &raw mut root,
                &raw mut child,
                &raw mut x,
                &raw mut y,
                &raw mut a,
                &raw mut b,
                &raw mut mask,
            );
            match &c.input {
                Some((xi, _)) => drop((xi.XIUngrabDevice)(c.display, self.input.master, self.time)),
                None => drop((c.x.XUngrabPointer)(c.display, self.time)),
            }
        }
        let data = [c_long::from(x), c_long::from(y), direction, 1, 1];
        c.ask_manager(window, c.atoms.NET_WM_MOVERESIZE, data);
        self.common.event(id, Event::Pointer(pointer));
    }

    fn cursor_id(&mut self, cursor: Cursor) -> XID {
        if let Some(known) = self.cursors.iter().find(|known| known.0 == cursor) {
            return known.1;
        }
        let id = create_cursor(&self.c, cursor, self.scale);
        self.cursors.push((cursor, id));
        id
    }

    /// The name of a window for the desktop's services.
    fn parent_name(&self, id: Option<WindowId>) -> String {
        id.and_then(|id| self.window(id))
            .map_or_else(String::new, |w| format!("x11:{:x}", w.window))
    }
}

fn state(w: &XWindow) -> WindowState {
    WindowState {
        maximized: w.maximized,
        fullscreen: w.fullscreen,
        hidden: w.minimized,
        covered: false,
    }
}

fn translate(c: &Connection, from: Window, to: Window, x: i32, y: i32) -> (i32, i32) {
    let (mut out_x, mut out_y, mut child) = (0, 0, 0);
    // SAFETY: the results are written to valid places.
    unsafe {
        (c.x.XTranslateCoordinates)(
            c.display,
            from,
            to,
            x,
            y,
            &raw mut out_x,
            &raw mut out_y,
            &raw mut child,
        );
    }
    (out_x, out_y)
}

fn create_cursor(c: &Connection, cursor: Cursor, scale: f32) -> XID {
    // Names in cursor themes, and shapes every server has.
    let (names, shape): (&[&std::ffi::CStr], u32) = match cursor {
        Cursor::Arrow => (&[c"default", c"left_ptr"], 68),
        Cursor::Pointer => (&[c"pointer", c"hand2"], 60),
        Cursor::Text => (&[c"text", c"xterm"], 152),
        Cursor::Grab => (&[c"grab", c"openhand", c"hand1"], 58),
        Cursor::Grabbing => (&[c"grabbing", c"closedhand", c"fleur"], 52),
        Cursor::Crosshair => (&[c"crosshair", c"cross"], 34),
        Cursor::Move => (&[c"move", c"all-scroll", c"fleur"], 52),
        Cursor::ResizeHorizontal => (&[c"ew-resize", c"sb_h_double_arrow"], 108),
        Cursor::ResizeVertical => (&[c"ns-resize", c"sb_v_double_arrow"], 116),
        Cursor::ResizeFalling => (&[c"nwse-resize", c"bottom_right_corner"], 14),
        Cursor::ResizeRising => (&[c"nesw-resize", c"bottom_left_corner"], 12),
        Cursor::NotAllowed => (&[c"not-allowed", c"crossed_circle"], 0),
        Cursor::Wait => (&[c"wait", c"watch"], 150),
        Cursor::Hidden => {
            // SAFETY: a picture of 8 by 8 bits is 8 bytes. The cursor keeps what it needs of it.
            unsafe {
                let mut color = [0u8; 16];
                let bits =
                    (c.x.XCreateBitmapFromData)(c.display, c.root, [0i8; 8].as_ptr().cast(), 8, 8);
                let id = (c.x.XCreatePixmapCursor)(
                    c.display,
                    bits,
                    bits,
                    &raw mut color,
                    &raw mut color,
                    0,
                    0,
                );
                (c.x.XFreePixmap)(c.display, bits);
                return id;
            }
        }
    };
    if let Some(library) = &c.cursors {
        // SAFETY: the names are C strings.
        unsafe {
            if std::env::var_os("XCURSOR_SIZE").is_none() && scale > 1.0 {
                (library.XcursorSetDefaultSize)(c.display, (24.0 * scale) as c_int);
            }
            for name in names {
                let id = (library.XcursorLibraryLoadCursor)(c.display, name.as_ptr());
                if id != 0 {
                    return id;
                }
            }
        }
    }
    // SAFETY: a number of a shape.
    unsafe { (c.x.XCreateFontCursor)(c.display, shape) }
}

impl Desktop for X11 {
    fn theme_changed(&mut self) {
        for w in &self.windows {
            w.set_theme(&self.c, self.common.appearance.dark);
        }
    }

    fn copy(&mut self, what: Rc<dyn Copied>) {
        let types = self.c.atoms(&what.types());
        self.data
            .copy(&self.c, Place::Clipboard, what, types, self.time);
    }

    fn read_types(&mut self, done: TypesDone) {
        self.data.read_types(&self.c, Place::Clipboard, done);
    }

    fn read_as(&mut self, names: Vec<String>, done: Done) {
        let types = self.c.atoms(&names);
        self.data
            .read_as(&self.c, Place::Clipboard, types, data::MORE_PATIENCE, done);
    }

    fn descriptor(&self) -> i32 {
        // SAFETY: the connection is open.
        unsafe { (self.c.x.XConnectionNumber)(self.c.display) }
    }

    fn pump(&mut self) -> Result<(), Error> {
        // SAFETY: `XNextEvent` fills in the event, and doesn't wait because there is one.
        unsafe {
            while (self.c.x.XPending)(self.c.display) > 0 && !self.c.is_broken() {
                let mut event = XEvent { pad: [0; 24] };
                (self.c.x.XNextEvent)(self.c.display, &raw mut event);
                let filtered = (self.c.x.XFilterEvent)(&raw mut event, 0) != 0;
                if let Some(ime) = self.im.take_preedit()
                    && let Some(w) = self.windows.iter().find(|w| self.im.has_field(w.window))
                {
                    self.common.event(w.id, Event::Ime(ime));
                }
                if !filtered {
                    self.handle(&mut event);
                }
            }
        }
        if self.c.is_broken() {
            return Err(Error::new("the X server has closed the connection"));
        }
        self.common.retrieve(&mut self.data.keyed);
        for w in &mut self.windows {
            w.clock.pump();
        }
        Ok(())
    }

    fn flush(&mut self) -> bool {
        const ALREADY: c_int = 0;
        // SAFETY: the connection is open.
        let waiting = unsafe {
            (self.c.x.XFlush)(self.c.display);
            (self.c.x.XEventsQueued)(self.c.display, ALREADY) > 0
        };
        for w in &mut self.windows {
            w.clock.pump();
        }
        let now = super::now();
        waiting || self.c.is_broken() || self.ready(now).is_some()
    }

    fn timers(&mut self, now: f64) -> Option<f64> {
        if self.shown && self.im.needs_update() {
            self.im.update(&self.c);
        }
        self.data.give_up(&self.c, now, &mut self.common.queue);
        let frames = self
            .windows
            .iter()
            .filter(|w| w.wants_frame && w.is_visible())
            .map(|w| w.clock.deadline().max(now + 1.0));
        frames.chain(self.data.deadline()).reduce(f64::min)
    }

    fn ready(&mut self, now: f64) -> Option<WindowId> {
        let c = &self.c;
        let ready = |w: &mut XWindow| {
            w.wants_frame
                && w.is_visible()
                && !w.buffer.as_ref().is_some_and(|b| b.busy)
                && (w.urgent || w.clock.ready(now))
        };
        // A window that isn't visible has nothing to finish.
        for w in &mut self.windows {
            if !w.is_visible() {
                w.finish_resize(c);
            }
        }
        self.windows
            .iter_mut()
            .find_map(|w| ready(w).then_some(w.id))
    }

    fn begin_frame(&mut self, id: WindowId) -> Option<Canvas> {
        let now = super::now();
        let w = self.windows.iter_mut().find(|w| w.id == id)?;
        w.wants_frame = false;
        w.urgent = false;
        let Metrics {
            width,
            height,
            scale,
            ..
        } = w.metrics;
        let time = w.clock.next_picture(now);
        let external = w.is_external();
        let mut canvas = Canvas {
            memory: None,
            previous: None,
            width,
            height,
            stride: 0,
            scale,
            age: 0,
            stale: Damage::ALL,
            time,
        };
        if !external {
            let buffer = w.buffer(&self.c)?;
            canvas.memory = Some(buffer.memory.clone());
            canvas.stride = buffer.stride;
            if buffer.content.is_some() {
                canvas.age = 1;
                canvas.stale = Damage::NONE;
            }
        }
        Some(canvas)
    }

    fn end_frame(&mut self, id: WindowId, canvas: Canvas, damage: Damage) {
        let now = super::now();
        let c = &self.c;
        let Some(w) = self.windows.iter_mut().find(|w| w.id == id) else {
            return;
        };
        w.clock.frame_drawn(now);
        if let Some(buffer) = &mut w.buffer
            && canvas.memory.is_some()
        {
            buffer.content = Some((canvas.width, canvas.height));
            // The first picture in a buffer is all new, whatever the program says.
            let damage = if canvas.age == 0 { Damage::ALL } else { damage };
            w.show(c, &damage);
            w.update_background(c);
        }
        w.finish_resize(c);
        self.shown = true;
        // SAFETY: the connection is open.
        unsafe { (c.x.XFlush)(c.display) };
    }

    fn finish(&mut self) {
        for w in std::mem::take(&mut self.windows) {
            self.im.window_closed(&self.c, w.window);
            w.destroy(&self.c);
        }
        self.im.finish(&self.c);
        // Without this the text on the clipboard would end with us.
        if self.data.hand_over(&self.c) {
            let start = super::now();
            while !self.data.is_handed_over() && self.pump().is_ok() {
                // Also gives others what is made at last.
                let now = super::now();
                self.data.give_up(&self.c, now, &mut self.common.queue);
                let patience = if self.data.is_making() {
                    10_000.0
                } else {
                    1000.0
                };
                if now >= start + patience {
                    break;
                }
                if !self.flush() {
                    let mut fd = libc::pollfd {
                        fd: self.descriptor(),
                        events: libc::POLLIN,
                        revents: 0,
                    };
                    // SAFETY: one valid entry.
                    unsafe { libc::poll(&raw mut fd, 1, 50) };
                }
            }
        }
    }
}

impl Backend for X11 {
    fn open_window(&mut self, options: WindowOptions) -> Result<WindowId, Error> {
        let id = self.common.window_id();
        let parent = options
            .parent
            .and_then(|p| self.window(p))
            .map(|w| w.window);
        let window = XWindow::create(
            &self.c,
            self.present.clone(),
            id,
            &self.common.options,
            options,
            parent,
            self.common.appearance.dark,
            self.scale,
        )?;
        self.windows.push(window);
        Ok(id)
    }

    fn close_window(&mut self, id: WindowId) {
        if let Some(i) = self.windows.iter().position(|w| w.id == id) {
            let w = self.windows.remove(i);
            self.im.window_closed(&self.c, w.window);
            w.destroy(&self.c);
        }
    }

    fn windows(&self) -> Vec<WindowId> {
        self.windows.iter().map(|w| w.id).collect()
    }

    fn metrics(&self, id: WindowId) -> Option<Metrics> {
        self.window(id).map(|w| w.metrics)
    }

    fn state(&self, id: WindowId) -> WindowState {
        self.window(id).map(state).unwrap_or_default()
    }

    fn set_title(&mut self, id: WindowId, title: &str) {
        if let Some(i) = self.windows.iter().position(|w| w.id == id) {
            let w = &mut self.windows[i];
            if w.options.title != title {
                title.clone_into(&mut w.options.title);
                w.set_title(&self.c);
            }
        }
    }

    fn set_size(&mut self, id: WindowId, size: Size) {
        let scale = self.scale;
        let c = &self.c;
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
            w.options.size = size;
            if !w.options.resizable {
                w.set_limits(c);
            }
            let pixels = |v: f32| (v * scale).round().clamp(1.0, 32767.0) as u32;
            let (width, height) = (pixels(size.width), pixels(size.height));
            // SAFETY: the window exists.
            unsafe { (c.x.XResizeWindow)(c.display, w.window, width, height) };
        }
    }

    fn set_limits(&mut self, id: WindowId, min: Option<Size>, max: Option<Size>) {
        if let Some(i) = self.windows.iter().position(|w| w.id == id) {
            let w = &mut self.windows[i];
            (w.options.min_size, w.options.max_size) = (min, max);
            w.set_limits(&self.c);
        }
    }

    fn set_maximized(&mut self, id: WindowId, on: bool) {
        let a = &self.c.atoms;
        let states = [a.NET_WM_STATE_MAXIMIZED_HORZ, a.NET_WM_STATE_MAXIMIZED_VERT];
        self.change_state(id, on, states);
    }

    fn set_fullscreen(&mut self, id: WindowId, on: bool) {
        self.change_state(id, on, [self.c.atoms.NET_WM_STATE_FULLSCREEN, 0]);
    }

    fn minimize(&mut self, id: WindowId) {
        if let Some(w) = self.window(id) {
            // SAFETY: the window exists.
            unsafe { (self.c.x.XIconifyWindow)(self.c.display, w.window, self.c.screen) };
        }
    }

    fn focus(&mut self, id: WindowId) {
        // After a click on a notification, the desktop says when it was: at the end of a name for what the user has started.
        let given = self.common.token.take();
        let clicked = given.and_then(|t| t.rsplit_once("_TIME")?.1.parse::<u32>().ok());
        if let Some(w) = self.window(id) {
            let data = [1, clicked.unwrap_or(self.time as u32) as c_long, 0, 0, 0];
            self.c
                .ask_manager(w.window, self.c.atoms.NET_ACTIVE_WINDOW, data);
        }
    }

    fn start_move(&mut self, id: WindowId) {
        self.hand_over_pointer(id, 8);
    }

    fn start_resize(&mut self, id: WindowId, edge: Edge) {
        let direction = match edge {
            Edge::TopLeft => 0,
            Edge::Top => 1,
            Edge::TopRight => 2,
            Edge::Right => 3,
            Edge::BottomRight => 4,
            Edge::Bottom => 5,
            Edge::BottomLeft => 6,
            Edge::Left => 7,
        };
        self.hand_over_pointer(id, direction);
    }

    fn request_frame(&mut self, id: WindowId) {
        if let Some(w) = self.window_mut(id) {
            w.wants_frame = true;
        }
    }

    fn set_presentation(&mut self, id: WindowId, presentation: Presentation) {
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
            w.options.presentation = presentation;
            // What a buffer from before has isn't on the screen any more.
            w.free_buffer(&self.c);
        }
        self.request_frame(id);
    }

    fn raw_window(&self, id: WindowId) -> Option<RawWindow> {
        let w = self.window(id)?;
        let mut window = XlibWindowHandle::new(w.window);
        let format = match &self.c.transparent {
            Some(format) if w.options.transparent => format,
            _ => &self.c.opaque,
        };
        // SAFETY: the visual belongs to the open connection.
        window.visual_id = unsafe { (self.c.x.XVisualIDFromVisual)(format.visual) };
        let display = std::ptr::NonNull::new(self.c.display);
        Some(RawWindow {
            window: RawWindowHandle::Xlib(window),
            display: RawDisplayHandle::Xlib(XlibDisplayHandle::new(display, self.c.screen)),
        })
    }

    fn wake_at(&mut self, time: Option<f64>) {
        self.common.wake_at = time;
    }

    fn waker(&self) -> Waker {
        Waker(self.common.wake.clone())
    }

    fn quit(&mut self) {
        self.common.quit = true;
    }

    fn set_cursor(&mut self, id: WindowId, cursor: Cursor) {
        if self.window(id).is_none_or(|w| w.cursor == cursor) {
            return;
        }
        let shape = self.cursor_id(cursor);
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
            w.cursor = cursor;
            // SAFETY: both exist.
            unsafe { (self.c.x.XDefineCursor)(self.c.display, w.window, shape) };
        }
    }

    fn set_text_input(&mut self, id: WindowId, input: Option<TextInput>) {
        let Some(w) = self.window(id) else { return };
        let scale = w.metrics.scale;
        let pixels = |v: f32| (v * scale) as i16;
        let spot = input.map(|input| XPoint {
            x: pixels(input.caret.x),
            y: pixels(input.caret.y + input.caret.height),
        });
        self.im.set_field(&self.c, w.window, spot);
    }

    fn read_clipboard(&mut self, request: RequestId) {
        let queue = &mut self.common.queue;
        self.data.read(&self.c, Place::Clipboard, request, queue);
    }

    fn write_clipboard(&mut self, text: &str) {
        self.data.write(&self.c, Place::Clipboard, text, self.time);
    }

    fn read_primary(&mut self, request: RequestId) {
        if self.common.pastes_primary() {
            let queue = &mut self.common.queue;
            self.data.read(&self.c, Place::Primary, request, queue);
        } else {
            self.common.notice(Notice::Clipboard(request, None));
        }
    }

    fn write_primary(&mut self, text: &str) {
        if self.common.options.primary_selection {
            self.data.write(&self.c, Place::Primary, text, self.time);
        }
    }

    fn open_url(&mut self, url: &str) -> bool {
        self.common.portal.open_url("", url, None)
    }

    fn open_dialog(&mut self, window: Option<WindowId>, request: RequestId, dialog: Dialog) {
        let parent = self.parent_name(window);
        self.common.portal.open_dialog(&parent, request, dialog);
    }

    fn common(&mut self) -> &mut Common {
        &mut self.common
    }

    fn appearance(&self) -> Appearance {
        self.common.appearance.clone()
    }

    #[cfg(feature = "accessibility")]
    fn accessibility_active(&self, window: WindowId) -> bool {
        self.common.access.is_active(window)
    }

    #[cfg(feature = "accessibility")]
    fn update_accessibility(&mut self, window: WindowId, update: accesskit::TreeUpdate) {
        self.common.access.update(window, update);
    }
}
