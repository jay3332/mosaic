//! Windows of X11 and what is in them.

use std::ffi::{c_int, c_long, c_uint, c_ulong};
use std::rc::Rc;

use super::connection::Connection;
use super::ffi::*;
use super::vsync::{Clock, Present};
use crate::geometry::{Damage, Metrics, PxRect, Size};
use crate::options::{Cursor, Icon, Options, Presentation, WindowId, WindowOptions};
use crate::platform::memory::Memory;
use crate::shell::Error;

/// The picture of a window as we have it.
pub(super) struct Buffer {
    pub(super) memory: Rc<Memory>,
    /// The server's number for it, when it is shared.
    pub(super) segment: Option<c_ulong>,
    pub(super) stride: u32,
    rows: u32,
    /// The size of the last frame drawn into it, if there is one.
    pub(super) content: Option<(u32, u32)>,
    /// The server is still reading.
    pub(super) busy: bool,
}

pub(super) struct XWindow {
    pub(super) id: WindowId,
    pub(super) window: Window,
    pub(super) options: WindowOptions,
    pub(super) metrics: Metrics,
    pub(super) position: Option<(i32, i32)>,
    pub(super) maximized: bool,
    pub(super) fullscreen: bool,
    pub(super) minimized: bool,
    pub(super) mapped: bool,
    pub(super) focused: bool,
    pub(super) wants_frame: bool,
    /// The next frame can't wait for the display: the window has just appeared or was resized.
    pub(super) urgent: bool,
    pub(super) buffer: Option<Buffer>,
    pub(super) clock: Clock,
    pub(super) cursor: Cursor,
    /// Tells the window manager when a resize is finished.
    pub(super) counter: Option<XID>,
    pub(super) resize: Option<XSyncValue>,
    gc: Gc,
    depth: c_int,
    background: u32,
}

impl XWindow {
    #[allow(clippy::too_many_arguments)] // Each comes from somewhere else.
    pub(super) fn create(
        c: &Connection,
        present: Option<Rc<Present>>,
        id: WindowId,
        app: &Options,
        options: WindowOptions,
        parent: Option<Window>,
        dark: bool,
        scale: f32,
    ) -> Result<Self, Error> {
        let format = match (&c.transparent, options.transparent) {
            (Some(format), true) => *format,
            _ => c.opaque,
        };
        let pixels = |v: f32| ((v * scale).round() as i32).clamp(1, 32767);
        let (width, height) = (pixels(options.size.width), pixels(options.size.height));
        let (x, y) = options.position.map_or((0, 0), |p| {
            ((p.x * scale).round() as i32, (p.y * scale).round() as i32)
        });
        let background = match (options.transparent, dark) {
            (true, _) => 0,
            (_, true) => 0xff1e_1e1e,
            _ => 0xffff_ffff,
        };
        let event_mask = KeyPressMask
            | KeyReleaseMask
            | ExposureMask
            | StructureNotifyMask
            | FocusChangeMask
            | PropertyChangeMask;
        // SAFETY: a plain C struct for which zero is valid. Only the fields named in the mask are read.
        let mut attributes: XSetWindowAttributes = unsafe { std::mem::zeroed() };
        attributes.background_pixel = c_ulong::from(background);
        attributes.bit_gravity = NorthWestGravity;
        attributes.event_mask = event_mask;
        attributes.colormap = format.colormap;
        let mask = CWBackPixel | CWBorderPixel | CWBitGravity | CWEventMask | CWColormap;
        let mut window = 0;
        let created = c.check(|| {
            // SAFETY: the visual, the depth and the color map belong together.
            window = unsafe {
                (c.x.XCreateWindow)(
                    c.display,
                    c.root,
                    x,
                    y,
                    width as c_uint,
                    height as c_uint,
                    0,
                    format.depth,
                    1, // InputOutput
                    format.visual,
                    mask,
                    &raw mut attributes,
                )
            };
        });
        if !created {
            return Err(Error::new("the X server refused to create a window"));
        }
        // SAFETY: the window exists.
        let gc = unsafe { (c.x.XCreateGC)(c.display, window, 0, std::ptr::null_mut()) };
        let mut this = Self {
            id,
            window,
            metrics: Metrics::from_pixels(width as u32, height as u32, scale),
            position: None,
            maximized: options.maximized,
            fullscreen: options.fullscreen,
            minimized: false,
            mapped: false,
            focused: false,
            wants_frame: true,
            urgent: true,
            buffer: None,
            clock: Clock::new(present, window),
            cursor: Cursor::Arrow,
            counter: None,
            resize: None,
            gc,
            depth: format.depth,
            background,
            options,
        };
        this.fit(c);
        this.describe(c, app, parent, dark);
        // SAFETY: the window exists.
        unsafe { (c.x.XMapRaised)(c.display, window) };
        Ok(this)
    }

    /// Makes the window smaller before it appears, if the desktop has less room for it and its frame.
    fn fit(&mut self, c: &Connection) {
        let scale = self.metrics.scale;
        let room = c.room();
        let first = |frame: (i32, i32)| {
            let px = |all: i32, frame: i32| ((all - frame).max(1) as f32 / scale).floor();
            let room = Size::new(px(room.0, frame.0), px(room.1, frame.1));
            self.options.first_size(room)
        };
        // The window manager is only asked where its answer can matter.
        let guess = (100.0 * scale) as i32;
        if first((guess, guess)) == self.options.size {
            return;
        }
        let size = first(match self.options.decorations {
            true => c.frame_around(self.window),
            false => (0, 0),
        });
        if size == self.options.size {
            return;
        }
        self.options.size = size;
        let pixels = |v: f32| ((v * scale).round() as u32).clamp(1, 32767);
        let (width, height) = (pixels(size.width), pixels(size.height));
        self.metrics = Metrics::from_pixels(width, height, scale);
        // SAFETY: the window exists.
        unsafe { (c.x.XResizeWindow)(c.display, self.window, width, height) };
    }

    /// Tells the window manager everything it wants to know before the window appears.
    fn describe(&mut self, c: &Connection, app: &Options, parent: Option<Window>, dark: bool) {
        let a = &c.atoms;
        let window = self.window;
        self.set_title(c);
        self.set_limits(c);
        let name = app.id.rsplit('.').next().unwrap_or_default();
        let (name, class) = (Connection::text(name), Connection::text(&app.id));
        let mut hint = XClassHint {
            res_name: name.as_ptr(),
            res_class: class.as_ptr(),
        };
        let mut protocols = [a.WM_DELETE_WINDOW, a.NET_WM_PING, a.NET_WM_SYNC_REQUEST];
        if c.counters
            && let Some(ext) = &c.ext
        {
            // SAFETY: the extension was initialized.
            let counter = unsafe { (ext.XSyncCreateCounter)(c.display, XSyncValue::default()) };
            c.set_property(
                window,
                a.NET_WM_SYNC_REQUEST_COUNTER,
                XA_CARDINAL,
                &[counter as c_long],
            );
            self.counter = Some(counter);
        }
        let n = if self.counter.is_some() { 3 } else { 2 };
        // SAFETY: the window exists, and the strings and the array live until the calls return.
        unsafe {
            (c.x.XSetClassHint)(c.display, window, &raw mut hint);
            (c.x.XSetWMProtocols)(c.display, window, protocols.as_mut_ptr(), n);
            if let Some(parent) = parent {
                (c.x.XSetTransientForHint)(c.display, window, parent);
            }
        }
        let kind = if parent.is_some() {
            a.NET_WM_WINDOW_TYPE_DIALOG
        } else {
            a.NET_WM_WINDOW_TYPE_NORMAL
        };
        c.set_property(window, a.NET_WM_WINDOW_TYPE, XA_ATOM, &[kind as c_long]);
        c.set_property(
            window,
            a.NET_WM_PID,
            XA_CARDINAL,
            &[std::process::id() as c_long],
        );
        let mut host = [0u8; 256];
        // SAFETY: one byte less than the array has, so that it stays terminated.
        unsafe { libc::gethostname(host.as_mut_ptr().cast(), host.len() - 1) };
        let len = host.iter().position(|&b| b == 0).unwrap_or(0);
        c.set_bytes(window, a.WM_CLIENT_MACHINE, XA_STRING, &host[..len]);
        if !self.options.decorations {
            // Only the field for decorations counts, and it says none.
            c.set_property(window, a.MOTIF_WM_HINTS, a.MOTIF_WM_HINTS, &[2, 0, 0, 0, 0]);
        }
        let mut states = Vec::new();
        if self.maximized {
            states.push(a.NET_WM_STATE_MAXIMIZED_HORZ as c_long);
            states.push(a.NET_WM_STATE_MAXIMIZED_VERT as c_long);
        }
        if self.fullscreen {
            states.push(a.NET_WM_STATE_FULLSCREEN as c_long);
        }
        if !states.is_empty() {
            c.set_property(window, a.NET_WM_STATE, XA_ATOM, &states);
        }
        if let Some(icon) = self.options.icon.take().filter(Icon::is_valid) {
            c.set_property(window, a.NET_WM_ICON, XA_CARDINAL, &icon_property(&icon));
        }
        if let Ok(id) = std::env::var("DESKTOP_STARTUP_ID") {
            c.set_bytes(window, a.NET_STARTUP_ID, a.UTF8_STRING, id.as_bytes());
        }
        self.set_theme(c, dark);
        c.set_property(window, a.XdndAware, XA_ATOM, &[5]);
        self.select_input(c);
    }

    fn select_input(&self, c: &Connection) {
        let Some((xi, _)) = &c.input else {
            // Without XInput the pointer sends core events.
            let mask = KeyPressMask
                | KeyReleaseMask
                | ExposureMask
                | StructureNotifyMask
                | FocusChangeMask
                | PropertyChangeMask
                | ButtonPressMask
                | ButtonReleaseMask
                | PointerMotionMask
                | EnterWindowMask
                | LeaveWindowMask;
            // SAFETY: the window exists.
            unsafe { (c.x.XSelectInput)(c.display, self.window, mask) };
            return;
        };
        let mut bits = [0u8; 3];
        for event in [
            XI_DeviceChanged,
            XI_ButtonPress,
            XI_ButtonRelease,
            XI_Motion,
            XI_Enter,
            XI_Leave,
            XI_TouchBegin,
            XI_TouchUpdate,
            XI_TouchEnd,
        ] {
            bits[event as usize / 8] |= 1 << (event % 8);
        }
        let mut mask = XIEventMask {
            deviceid: XIAllMasterDevices,
            mask_len: bits.len() as c_int,
            mask: bits.as_mut_ptr(),
        };
        // SAFETY: the window exists and the mask lives until the call returns.
        unsafe { (xi.XISelectEvents)(c.display, self.window, &raw mut mask, 1) };
    }

    pub(super) fn set_title(&self, c: &Connection) {
        let a = &c.atoms;
        let title = self.options.title.as_bytes();
        for name in [a.NET_WM_NAME, a.NET_WM_ICON_NAME, a.WM_NAME] {
            c.set_bytes(self.window, name, a.UTF8_STRING, title);
        }
    }

    /// Asks for a title bar that fits dark contents.
    pub(super) fn set_theme(&self, c: &Connection, dark: bool) {
        let a = &c.atoms;
        let variant: &[u8] = if dark { b"dark" } else { b"light" };
        c.set_bytes(self.window, a.GTK_THEME_VARIANT, a.UTF8_STRING, variant);
    }

    pub(super) fn set_limits(&self, c: &Connection) {
        let scale = self.metrics.scale;
        let pixels = |size: Size| {
            let one = |v: f32| ((v * scale).round() as c_int).clamp(1, 32767);
            (one(size.width), one(size.height))
        };
        // SAFETY: a plain C struct for which zero is valid.
        let mut hints: XSizeHints = unsafe { std::mem::zeroed() };
        hints.flags = PSize | PWinGravity;
        hints.win_gravity = NorthWestGravity;
        if self.options.position.is_some() {
            hints.flags |= PPosition | 1; // USPosition
            hints.win_gravity = StaticGravity;
        }
        let (mut min, mut max) = (self.options.min_size, self.options.max_size);
        if !self.options.resizable {
            (min, max) = (Some(self.options.size), Some(self.options.size));
        }
        if let Some(size) = min {
            hints.flags |= PMinSize;
            (hints.min_width, hints.min_height) = pixels(size);
        }
        if let Some(size) = max {
            hints.flags |= PMaxSize;
            (hints.max_width, hints.max_height) = pixels(size);
        }
        // SAFETY: the window exists and the struct lives until the call returns.
        unsafe { (c.x.XSetWMNormalHints)(c.display, self.window, &raw mut hints) };
    }

    /// Finds room for a frame of the current size. None while the server still reads the last one or when there is no memory.
    pub(super) fn buffer(&mut self, c: &Connection) -> Option<&mut Buffer> {
        let (width, height) = (self.metrics.width, self.metrics.height);
        let fits = |b: &Buffer| {
            // Not much larger than needed either.
            b.stride >= width
                && b.rows >= height
                && b.memory.len() / 4 <= (width as usize + 256) * (height as usize + 256) * 2
        };
        if !self.buffer.as_ref().is_some_and(fits) {
            self.free_buffer(c);
            // Some more, so that not every step of a resize needs new memory.
            let (stride, rows) = (width.next_multiple_of(128), height.next_multiple_of(128));
            self.buffer = Some(Buffer::new(c, stride, rows)?);
        }
        let buffer = self.buffer.as_mut()?;
        if buffer.content != Some((width, height)) {
            buffer.content = None;
        }
        (!buffer.busy).then_some(buffer)
    }

    pub(super) fn free_buffer(&mut self, c: &Connection) {
        if let Some(buffer) = self.buffer.take()
            && let (Some(segment), Some(ext)) = (buffer.segment, &c.ext)
        {
            let mut info = segment_info(segment, &buffer.memory);
            // SAFETY: the segment was attached. The server finishes earlier requests that use it first.
            unsafe { (ext.XShmDetach)(c.display, &raw mut info) };
        }
    }

    /// Copies parts of the picture to the window.
    pub(super) fn show(&mut self, c: &Connection, damage: &Damage) {
        let Some(buffer) = &mut self.buffer else {
            return;
        };
        let Some((width, height)) = buffer.content else {
            return;
        };
        // The picture may be older than the window's size.
        let damage = damage.clipped(width, height);
        let count = damage.rects().len();
        let mut image = buffer.image(self.depth);
        // SAFETY: Xlib fills in its functions for this image.
        unsafe { (c.x.XInitImage)(&raw mut image) };
        for (i, r) in damage.rects().iter().enumerate() {
            let PxRect {
                x,
                y,
                width,
                height,
            } = *r;
            let (w, h) = (width as c_uint, height as c_uint);
            // SAFETY: the area lies in the buffer, which stays unchanged until the server says that it is done, or in the other case until the
            // call returns.
            unsafe {
                match (&c.ext, buffer.segment) {
                    (Some(ext), Some(segment)) => {
                        let mut info = segment_info(segment, &buffer.memory);
                        image.obdata = (&raw mut info).cast();
                        let last = i + 1 == count;
                        (ext.XShmPutImage)(
                            c.display,
                            self.window,
                            self.gc,
                            &raw mut image,
                            x,
                            y,
                            x,
                            y,
                            w,
                            h,
                            c_int::from(last),
                        );
                        buffer.busy = true;
                    }
                    _ => {
                        (c.x.XPutImage)(
                            c.display,
                            self.window,
                            self.gc,
                            &raw mut image,
                            x,
                            y,
                            x,
                            y,
                            w,
                            h,
                        );
                    }
                }
            }
        }
    }

    /// Lets the server fill what a larger window shows before its next frame with the color in the corner, rather than with whatever was there.
    pub(super) fn update_background(&mut self, c: &Connection) {
        let Some(buffer) = &self.buffer else { return };
        let Some((width, height)) = buffer.content else {
            return;
        };
        let last = (height as usize - 1) * buffer.stride as usize + width as usize - 1;
        // SAFETY: the pixel lies in the buffer, and only the server may be using it, for reading.
        let corner = unsafe { buffer.memory.pixels(last + 1).add(last).read() };
        if corner != self.background {
            self.background = corner;
            // SAFETY: the window exists.
            unsafe { (c.x.XSetWindowBackground)(c.display, self.window, c_ulong::from(corner)) };
        }
    }

    /// Tells the window manager that the window has its new size.
    pub(super) fn finish_resize(&mut self, c: &Connection) {
        if let (Some(value), Some(counter), Some(ext)) = (self.resize.take(), self.counter, &c.ext)
        {
            // SAFETY: the counter exists.
            unsafe { (ext.XSyncSetCounter)(c.display, counter, value) };
        }
    }

    pub(super) fn is_visible(&self) -> bool {
        self.mapped && !self.minimized
    }

    /// Whether the program draws with a GPU.
    pub(super) fn is_external(&self) -> bool {
        self.options.presentation == Presentation::External
    }

    pub(super) fn destroy(mut self, c: &Connection) {
        self.free_buffer(c);
        // SAFETY: all of these belong to the window and are not used again.
        unsafe {
            if let (Some(counter), Some(ext)) = (self.counter, &c.ext) {
                (ext.XSyncDestroyCounter)(c.display, counter);
            }
            (c.x.XFreeGC)(c.display, self.gc);
            (c.x.XDestroyWindow)(c.display, self.window);
        }
    }
}

fn segment_info(segment: c_ulong, memory: &Memory) -> XShmSegmentInfo {
    XShmSegmentInfo {
        shmseg: segment,
        shmid: memory.segment_id().unwrap_or(-1),
        shmaddr: memory.pixels(0).cast(),
        readOnly: 1,
    }
}

impl Buffer {
    fn new(c: &Connection, stride: u32, rows: u32) -> Option<Self> {
        let len = stride as usize * rows as usize * 4;
        let shared = if c.shm.get() {
            Self::shared(c, len)
        } else {
            None
        };
        let (memory, segment) = match shared {
            Some((memory, segment)) => (memory, Some(segment)),
            None => (Memory::private(len)?, None),
        };
        Some(Self {
            memory: Rc::new(memory),
            segment,
            stride,
            rows,
            content: None,
            busy: false,
        })
    }

    fn shared(c: &Connection, len: usize) -> Option<(Memory, c_ulong)> {
        let ext = c.ext.as_ref()?;
        let memory = Memory::segment(len)?;
        let mut info = segment_info(0, &memory);
        let attached = c.check(|| {
            // SAFETY: the segment exists. Xlib chooses the number.
            unsafe { (ext.XShmAttach)(c.display, &raw mut info) };
        });
        memory.forget_segment();
        if !attached {
            // The server runs elsewhere, in a container or on another machine.
            c.shm.set(false);
            return None;
        }
        Some((memory, info.shmseg))
    }

    fn image(&self, depth: c_int) -> XImage {
        XImage {
            width: self.stride as c_int,
            height: self.rows as c_int,
            xoffset: 0,
            format: 2, // ZPixmap
            data: self.memory.pixels(0).cast(),
            byte_order: c_int::from(cfg!(target_endian = "big")),
            bitmap_unit: 32,
            bitmap_bit_order: 0,
            bitmap_pad: 32,
            depth,
            bytes_per_line: self.stride as c_int * 4,
            bits_per_pixel: 32,
            red_mask: 0xff_0000,
            green_mask: 0xff00,
            blue_mask: 0xff,
            obdata: std::ptr::null_mut(),
            functions: [std::ptr::null_mut(); 6],
        }
    }
}

/// `_NET_WM_ICON`: width, height, and pixels `0xAARRGGBB` that aren't premultiplied, each in a C long.
fn icon_property(icon: &Icon) -> Vec<c_long> {
    let (pixels, _) = icon.rgba.as_chunks::<4>();
    [icon.width, icon.height]
        .into_iter()
        .chain(
            pixels
                .iter()
                .map(|&[r, g, b, a]| u32::from_be_bytes([a, r, g, b])),
        )
        .map(|v| v as c_long)
        .collect()
}
