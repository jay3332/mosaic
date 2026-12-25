//! The connection to an X server, and what is asked of it once.

use std::cell::Cell;
use std::ffi::{CStr, CString, c_char, c_int, c_long, c_uchar, c_ulong, c_void};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use super::ffi::*;
use crate::clipboard::MAX_BYTES;
use crate::platform::dl::missing;
use crate::shell::Error;

/// How long a window manager may take to say how large its frames are.
const PATIENCE: Duration = Duration::from_millis(100);

/// The last error the server reported. Requests whose failure matters look at it after a round trip.
static LAST_ERROR: AtomicU8 = AtomicU8::new(0);

unsafe extern "C" fn on_error(_: *mut Display, error: *mut XErrorEvent) -> c_int {
    // Errors are normal: windows of other programs disappear while they are being talked to.
    // SAFETY: Xlib passes a valid event.
    LAST_ERROR.store(unsafe { (*error).error_code }, Ordering::Relaxed);
    0
}

/// Comes first. The one of libX11 writes a message, and ends the process itself when the server was stopped.
unsafe extern "C" fn before_disconnect(_: *mut Display) -> c_int {
    0
}

unsafe extern "C" fn on_disconnect(_: *mut Display, broken: *mut c_void) {
    // SAFETY: `Connection::open` passes a `Cell` that lives as long as the connection.
    unsafe { (*broken.cast::<Cell<bool>>()).set(true) };
}

macro_rules! atoms {
    ($($field:ident = $name:literal,)*) => {
        /// Names the server knows by number.
        #[allow(non_snake_case)]
        pub(super) struct Atoms { $(pub $field: Atom,)* }

        impl Atoms {
            fn intern(x: &Xlib, display: *mut Display) -> Self {
                let names = [$($name.as_ptr()),*];
                let mut atoms = [0; [$($name),*].len()];
                // SAFETY: both arrays have as many entries as passed, and the names are C strings.
                unsafe { (x.XInternAtoms)(display, names.as_ptr(), names.len() as c_int, 0, atoms.as_mut_ptr()) };
                let [$($field),*] = atoms;
                Self { $($field),* }
            }
        }
    };
}

atoms! {
    WM_PROTOCOLS = c"WM_PROTOCOLS",
    WM_DELETE_WINDOW = c"WM_DELETE_WINDOW",
    WM_STATE = c"WM_STATE",
    NET_WM_PING = c"_NET_WM_PING",
    NET_WM_SYNC_REQUEST = c"_NET_WM_SYNC_REQUEST",
    NET_WM_SYNC_REQUEST_COUNTER = c"_NET_WM_SYNC_REQUEST_COUNTER",
    NET_WM_NAME = c"_NET_WM_NAME",
    NET_WM_ICON_NAME = c"_NET_WM_ICON_NAME",
    WM_NAME = c"WM_NAME",
    NET_WM_ICON = c"_NET_WM_ICON",
    NET_WM_PID = c"_NET_WM_PID",
    WM_CLIENT_MACHINE = c"WM_CLIENT_MACHINE",
    NET_WM_STATE = c"_NET_WM_STATE",
    NET_WM_STATE_FULLSCREEN = c"_NET_WM_STATE_FULLSCREEN",
    NET_WM_STATE_MAXIMIZED_VERT = c"_NET_WM_STATE_MAXIMIZED_VERT",
    NET_WM_STATE_MAXIMIZED_HORZ = c"_NET_WM_STATE_MAXIMIZED_HORZ",
    NET_WM_STATE_HIDDEN = c"_NET_WM_STATE_HIDDEN",
    NET_WM_WINDOW_TYPE = c"_NET_WM_WINDOW_TYPE",
    NET_WM_WINDOW_TYPE_NORMAL = c"_NET_WM_WINDOW_TYPE_NORMAL",
    NET_WM_WINDOW_TYPE_DIALOG = c"_NET_WM_WINDOW_TYPE_DIALOG",
    NET_WM_MOVERESIZE = c"_NET_WM_MOVERESIZE",
    NET_ACTIVE_WINDOW = c"_NET_ACTIVE_WINDOW",
    NET_STARTUP_ID = c"_NET_STARTUP_ID",
    NET_SUPPORTED = c"_NET_SUPPORTED",
    NET_WORKAREA = c"_NET_WORKAREA",
    NET_CURRENT_DESKTOP = c"_NET_CURRENT_DESKTOP",
    NET_REQUEST_FRAME_EXTENTS = c"_NET_REQUEST_FRAME_EXTENTS",
    NET_FRAME_EXTENTS = c"_NET_FRAME_EXTENTS",
    MOTIF_WM_HINTS = c"_MOTIF_WM_HINTS",
    GTK_THEME_VARIANT = c"_GTK_THEME_VARIANT",
    UTF8_STRING = c"UTF8_STRING",
    TEXT = c"TEXT",
    TEXT_PLAIN = c"text/plain",
    TEXT_PLAIN_UTF8 = c"text/plain;charset=utf-8",
    TEXT_URI_LIST = c"text/uri-list",
    FILE_TRANSFER = c"application/vnd.portal.filetransfer",
    TARGETS = c"TARGETS",
    MULTIPLE = c"MULTIPLE",
    ATOM_PAIR = c"ATOM_PAIR",
    TIMESTAMP = c"TIMESTAMP",
    INCR = c"INCR",
    CLIPBOARD = c"CLIPBOARD",
    CLIPBOARD_MANAGER = c"CLIPBOARD_MANAGER",
    SAVE_TARGETS = c"SAVE_TARGETS",
    MOSAIC_CLIPBOARD = c"MOSAIC_CLIPBOARD",
    MOSAIC_DROP = c"MOSAIC_DROP",
    XdndAware = c"XdndAware",
    XdndEnter = c"XdndEnter",
    XdndPosition = c"XdndPosition",
    XdndStatus = c"XdndStatus",
    XdndLeave = c"XdndLeave",
    XdndDrop = c"XdndDrop",
    XdndFinished = c"XdndFinished",
    XdndSelection = c"XdndSelection",
    XdndTypeList = c"XdndTypeList",
    XdndActionCopy = c"XdndActionCopy",
    AbsPressure = c"Abs Pressure",
    AbsTiltX = c"Abs Tilt X",
    AbsTiltY = c"Abs Tilt Y",
}

/// How windows store their pixels.
#[derive(Clone, Copy)]
pub(super) struct Format {
    pub(super) visual: *mut Visual,
    pub(super) depth: c_int,
    pub(super) colormap: Colormap,
}

/// An open connection with the libraries it needs.
pub(super) struct Connection {
    pub(super) x: Xlib,
    pub(super) display: *mut Display,
    pub(super) screen: c_int,
    pub(super) root: Window,
    pub(super) atoms: Atoms,
    /// Shared memory and resize counters.
    pub(super) ext: Option<Xext>,
    pub(super) counters: bool,
    /// Whether the server shares memory with us. Not when it runs on another machine.
    pub(super) shm: Cell<bool>,
    pub(super) shm_event: c_int,
    /// XInput 2.2 and its extension number.
    pub(super) input: Option<(Xinput2, c_int)>,
    pub(super) cursors: Option<Xcursor>,
    keysyms: Option<KeySyms>,
    pub(super) opaque: Format,
    pub(super) transparent: Option<Format>,
    broken: Box<Cell<bool>>,
}

impl Connection {
    pub(super) fn open() -> Result<Self, Error> {
        let x = Xlib::load().ok_or_else(|| missing("libX11"))?;
        // SAFETY: the calls follow the documentation of Xlib. `display` is checked before it is used.
        unsafe {
            // GPU libraries may use the connection from other threads.
            (x.XInitThreads)();
            let display = (x.XOpenDisplay)(std::ptr::null());
            if display.is_null() {
                let name = std::env::var("DISPLAY").unwrap_or_default();
                return Err(Error::new(format!(
                    "can't connect to the X server {name:?}"
                )));
            }
            (x.XSetErrorHandler)(Some(on_error));
            let broken = Box::new(Cell::new(false));
            if let Some(io) = IoErrors::load() {
                let flag: *const Cell<bool> = &raw const *broken;
                (io.XSetIOErrorHandler)(before_disconnect);
                (io.XSetIOErrorExitHandler)(display, on_disconnect, flag.cast_mut().cast());
            }
            let screen = (x.XDefaultScreen)(display);
            let root = (x.XRootWindow)(display, screen);
            let atoms = Atoms::intern(&x, display);
            let Some(opaque) = format(&x, display, screen, root, 24) else {
                (x.XCloseDisplay)(display);
                return Err(Error::new("the X server has no screen with 24 bit colors"));
            };
            let transparent = format(&x, display, screen, root, 32);
            let mut connection = Self {
                display,
                screen,
                root,
                atoms,
                ext: Xext::load(),
                counters: false,
                shm: Cell::new(false),
                shm_event: -1,
                input: Xinput2::load().and_then(|xi| start_input(&x, xi, display)),
                cursors: Xcursor::load(),
                keysyms: KeySyms::load(),
                opaque,
                transparent,
                broken,
                x,
            };
            if let Some(ext) = &connection.ext {
                connection.shm.set((ext.XShmQueryExtension)(display) != 0);
                connection.shm_event = (ext.XShmGetEventBase)(display);
                let (mut major, mut minor) = (3, 1);
                connection.counters =
                    (ext.XSyncInitialize)(display, &raw mut major, &raw mut minor) != 0;
            }
            Ok(connection)
        }
    }

    /// Whether the server has gone away. After that Xlib still collects requests, but has only room for 16 kB of them and writes on behind that. So
    /// what a program may do often in a row must look here first.
    pub(super) fn is_broken(&self) -> bool {
        self.broken.get()
    }

    /// Runs requests and says whether the server accepted all of them. Takes a round trip.
    pub(super) fn check(&self, requests: impl FnOnce()) -> bool {
        LAST_ERROR.store(0, Ordering::Relaxed);
        requests();
        // SAFETY: the connection is open.
        unsafe { (self.x.XSync)(self.display, 0) };
        LAST_ERROR.load(Ordering::Relaxed) == 0
    }

    /// The character a key symbol stands for.
    pub(super) fn character(&self, sym: KeySym) -> Option<char> {
        let code = match sym {
            0x20..=0x7e | 0xa0..=0xff => sym as u32,
            0x0100_0100..=0x0110_ffff => sym as u32 - 0x0100_0000,
            // The keypad's.
            0xffaa..=0xffb9 => sym as u32 - 0xff80,
            0xffbd => u32::from('='),
            // SAFETY: a pure function of a number.
            _ => self
                .keysyms
                .as_ref()
                .map_or(0, |k| unsafe { (k.KeySymToUcs4)(sym) }),
        };
        char::from_u32(code).filter(|c| !c.is_control())
    }

    pub(super) fn set_property(&self, window: Window, name: Atom, kind: Atom, value: &[c_long]) {
        if self.is_broken() {
            return;
        }
        // SAFETY: format 32 means an array of C longs.
        unsafe {
            (self.x.XChangeProperty)(
                self.display,
                window,
                name,
                kind,
                32,
                PropModeReplace,
                value.as_ptr().cast(),
                value.len() as c_int,
            );
        }
    }

    pub(super) fn set_bytes(&self, window: Window, name: Atom, kind: Atom, value: &[u8]) {
        if self.is_broken() {
            return;
        }
        // SAFETY: format 8 means an array of bytes.
        unsafe {
            (self.x.XChangeProperty)(
                self.display,
                window,
                name,
                kind,
                8,
                PropModeReplace,
                value.as_ptr(),
                value.len() as c_int,
            );
        }
    }

    /// Reads a property: its type and its bytes. Items of 32 bits come as C longs, as Xlib gives them.
    pub(super) fn property(&self, window: Window, name: Atom, delete: bool) -> (Atom, Vec<u8>) {
        let mut out = Vec::new();
        let (mut kind, mut offset) = (0, 0);
        loop {
            let (mut format, mut items, mut left) = (0, 0, 0);
            let mut data: *mut c_uchar = std::ptr::null_mut();
            // SAFETY: all results are written to valid places. `data` holds `items` items of `format` bits, and is freed.
            unsafe {
                let failed = (self.x.XGetWindowProperty)(
                    self.display,
                    window,
                    name,
                    offset,
                    1 << 18,
                    c_int::from(delete),
                    0,
                    &raw mut kind,
                    &raw mut format,
                    &raw mut items,
                    &raw mut left,
                    &raw mut data,
                );
                if failed != 0 || data.is_null() {
                    return (kind, out);
                }
                let size = match format {
                    8 => 1,
                    16 => 2,
                    32 => size_of::<c_long>(),
                    _ => 0,
                };
                let bytes = items as usize * size;
                out.extend_from_slice(std::slice::from_raw_parts(data, bytes));
                (self.x.XFree)(data.cast());
                offset += (items as usize * format as usize / 32) as c_long;
            }
            if left == 0 || out.len() > MAX_BYTES || self.is_broken() {
                return (kind, out);
            }
        }
    }

    /// Reads a property with a list of numbers or atoms.
    pub(super) fn property_longs(&self, window: Window, name: Atom) -> Vec<c_ulong> {
        let (_, bytes) = self.property(window, name, false);
        let (longs, _) = bytes.as_chunks::<{ size_of::<c_ulong>() }>();
        longs.iter().map(|b| c_ulong::from_ne_bytes(*b)).collect()
    }

    /// The numbers of these names.
    pub(super) fn atoms(&self, names: &[impl AsRef<str>]) -> Vec<Atom> {
        let names = names.iter().map(|name| CString::new(name.as_ref()));
        let names: Vec<_> = names.map(Result::unwrap_or_default).collect();
        let pointers: Vec<_> = names.iter().map(|name| name.as_ptr()).collect();
        let mut atoms = vec![0; names.len()];
        let count = names.len() as c_int;
        // SAFETY: both arrays have as many entries as passed, and the names are C strings.
        unsafe {
            (self.x.XInternAtoms)(
                self.display,
                pointers.as_ptr(),
                count,
                0,
                atoms.as_mut_ptr(),
            );
        }
        atoms
    }

    /// The names of these numbers. What isn't one has none.
    pub(super) fn atom_names(&self, atoms: &[Atom]) -> Vec<String> {
        // Not all at once with `XGetAtomNames`: after a number that the server doesn't know, libX11 1.8 loses the answers to later requests.
        let name = |&atom: &Atom| {
            // SAFETY: the name is a C string that is ours, or null for a number that the server doesn't know. The error is ignored.
            unsafe {
                let name = (self.x.XGetAtomName)(self.display, atom);
                if name.is_null() {
                    return None;
                }
                let text = CStr::from_ptr(name).to_string_lossy().into_owned();
                (self.x.XFree)(name.cast());
                Some(text)
            }
        };
        atoms.iter().filter(|&&a| a != 0).filter_map(name).collect()
    }

    /// Sends a client message with 32 bit items.
    pub(super) fn send(
        &self,
        to: Window,
        window: Window,
        kind: Atom,
        data: [c_long; 5],
        mask: c_long,
    ) {
        let mut event = XEvent { pad: [0; 24] };
        event.client = XClientMessageEvent {
            any: XAnyEvent {
                type_: ClientMessage,
                serial: 0,
                send_event: 1,
                display: self.display,
                window,
            },
            message_type: kind,
            format: 32,
            data,
        };
        // SAFETY: the event is complete.
        unsafe { (self.x.XSendEvent)(self.display, to, 0, mask, &raw mut event) };
    }

    /// Asks the window manager for something.
    pub(super) fn ask_manager(&self, window: Window, kind: Atom, data: [c_long; 5]) {
        let mask = SubstructureNotifyMask | SubstructureRedirectMask;
        self.send(self.root, window, kind, data, mask);
    }

    /// The room that windows have: the desktop without its bars, or everything if no window manager says more. In pixels.
    pub(super) fn room(&self) -> (i32, i32) {
        let current = self.property_longs(self.root, self.atoms.NET_CURRENT_DESKTOP);
        let current = current.first().map_or(0, |desktop| *desktop as usize);
        let areas = self.property_longs(self.root, self.atoms.NET_WORKAREA);
        // Left, top, width and height for each desktop.
        let (areas, _) = areas.as_chunks::<4>();
        let area = areas.get(current).or(areas.first());
        match area {
            Some([_, _, width, height]) if *width > 0 && *height > 0 => {
                (*width as i32, *height as i32)
            }
            // SAFETY: plain queries about the screen that every display has.
            _ => unsafe {
                let screen = (self.x.XDefaultScreen)(self.display);
                (
                    (self.x.XDisplayWidth)(self.display, screen),
                    (self.x.XDisplayHeight)(self.display, screen),
                )
            },
        }
    }

    /// How much wider and higher the window manager will make a window that isn't shown yet. In pixels.
    pub(super) fn frame_around(&self, window: Window) -> (i32, i32) {
        let a = &self.atoms;
        let supported = self.property_longs(self.root, a.NET_SUPPORTED);
        if !supported.contains(&a.NET_REQUEST_FRAME_EXTENTS) {
            return (0, 0);
        }
        self.ask_manager(window, a.NET_REQUEST_FRAME_EXTENTS, [0; 5]);
        let start = Instant::now();
        loop {
            if let [left, right, top, bottom] = self.property_longs(window, a.NET_FRAME_EXTENTS)[..]
            {
                return ((left + right) as i32, (top + bottom) as i32);
            }
            // One that is busy doesn't keep the program waiting.
            if start.elapsed() > PATIENCE || self.is_broken() {
                return (0, 0);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Device pixels per logical pixel, from the font resolution that desktops set.
    pub(super) fn scale(&self) -> f32 {
        if let Some(scale) = std::env::var("MOSAIC_SCALE")
            .ok()
            .and_then(|s| s.parse().ok())
            && (0.5..=8.0).contains(&scale)
        {
            return scale;
        }
        // Read from the window, because Xlib keeps its copy from the start.
        let (_, resources) = self.property(self.root, XA_RESOURCE_MANAGER, false);
        parse_scale(&String::from_utf8_lossy(&resources))
    }

    /// Our name for other programs, as text for C.
    pub(super) fn text(text: &str) -> CString {
        CString::new(text.replace('\0', "")).unwrap_or_default()
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        // SAFETY: nothing uses the connection any more. After the server has gone there is nothing to close.
        unsafe {
            if !self.is_broken() {
                (self.x.XCloseDisplay)(self.display);
            }
        }
    }
}

fn parse_scale(resources: &str) -> f32 {
    resources
        .lines()
        .find_map(|line| line.strip_prefix("Xft.dpi:"))
        .and_then(|dpi| dpi.trim().parse::<f32>().ok())
        .map(|dpi| dpi / 96.0)
        .filter(|scale| (0.5..=8.0).contains(scale))
        .unwrap_or(1.0)
}

/// Finds colors with 8 bits per channel in the order all of our pixels have.
///
/// # Safety
/// `display` must be open.
unsafe fn format(
    x: &Xlib,
    display: *mut Display,
    screen: c_int,
    root: Window,
    depth: c_int,
) -> Option<Format> {
    const TRUE_COLOR: c_int = 4;
    // SAFETY: a plain C struct for which zero is valid. It is only read after the call filled it.
    unsafe {
        let mut info: XVisualInfo = std::mem::zeroed();
        let found = (x.XMatchVisualInfo)(display, screen, depth, TRUE_COLOR, &raw mut info);
        if found == 0 || (info.red_mask, info.blue_mask) != (0xff_0000, 0xff) {
            return None;
        }
        Some(Format {
            visual: info.visual,
            depth,
            colormap: (x.XCreateColormap)(display, root, info.visual, 0),
        })
    }
}

/// # Safety
/// `display` must be open.
unsafe fn start_input(x: &Xlib, xi: Xinput2, display: *mut Display) -> Option<(Xinput2, c_int)> {
    let (mut opcode, mut event, mut error) = (0, 0, 0);
    let (mut major, mut minor) = (2, 2);
    // SAFETY: the results are written to valid places.
    unsafe {
        let name: *const c_char = c"XInputExtension".as_ptr();
        let found = (x.XQueryExtension)(
            display,
            name,
            &raw mut opcode,
            &raw mut event,
            &raw mut error,
        );
        (found != 0
            && (xi.XIQueryVersion)(display, &raw mut major, &raw mut minor) == 0
            && (major, minor) >= (2, 2))
            .then_some((xi, opcode))
    }
}

/// A zero-terminated string from C.
///
/// # Safety
/// `text` must be null or a C string that stays valid during the call.
pub(super) unsafe fn string(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: as promised by the caller.
    unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::parse_scale;

    #[test]
    fn scale_comes_from_the_font_resolution() {
        assert_eq!(parse_scale("Xcursor.size:\t24\nXft.dpi:\t144\n"), 1.5);
        assert_eq!(parse_scale("Xft.dpi: 96"), 1.0);
        assert_eq!(parse_scale("Xft.dpi: 0"), 1.0);
        assert_eq!(parse_scale("Xft.dpi: lots"), 1.0);
        assert_eq!(parse_scale(""), 1.0);
    }
}
