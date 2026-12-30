//! `org.freedesktop.Notifications` of the desktop, with libdbus, which is loaded when it is needed.

use std::ffi::{CStr, CString, c_char, c_int, c_void};

use crate::services::dl::Library;

type Connection = *mut c_void;
type Message = *mut c_void;
/// `DBusMessageIter`, which has 72 bytes with pointers of 64 bits.
type Iter = [u64; 16];

struct Bus {
    connection: Connection,
    new_call:
        unsafe extern "C" fn(*const c_char, *const c_char, *const c_char, *const c_char) -> Message,
    start: unsafe extern "C" fn(Message, *mut Iter),
    add: unsafe extern "C" fn(*mut Iter, c_int, *const c_void) -> u32,
    open: unsafe extern "C" fn(*mut Iter, c_int, *const c_char, *mut Iter) -> u32,
    close: unsafe extern "C" fn(*mut Iter, *mut Iter) -> u32,
    send: unsafe extern "C" fn(Connection, Message, c_int, *mut c_void) -> Message,
    unref: unsafe extern "C" fn(Message),
    read: unsafe extern "C" fn(Message, *mut Iter) -> u32,
    kind: unsafe extern "C" fn(*mut Iter) -> c_int,
    enter: unsafe extern "C" fn(*mut Iter, *mut Iter),
    get: unsafe extern "C" fn(*mut Iter, *mut c_void),
    next: unsafe extern "C" fn(*mut Iter) -> u32,
    end: unsafe extern "C" fn(Connection),
    drop: unsafe extern "C" fn(Connection),
}

const ARRAY: c_int = b'a' as c_int;
const STRING: c_int = b's' as c_int;
const UINT32: c_int = b'u' as c_int;
const INT32: c_int = b'i' as c_int;

/// ms until the service has to answer.
const PATIENCE: c_int = 5000;

impl Bus {
    fn connect() -> Option<Self> {
        let library = Library::open(&[c"libdbus-1.so.3"])?;
        // SAFETY: these are the types of dbus.h. Errors may be null there.
        unsafe {
            let threads: unsafe extern "C" fn() -> u32 =
                library.get(c"dbus_threads_init_default")?;
            let connect: unsafe extern "C" fn(c_int, *mut c_void) -> Connection =
                library.get(c"dbus_bus_get_private")?;
            let exit_with_it: unsafe extern "C" fn(Connection, u32) =
                library.get(c"dbus_connection_set_exit_on_disconnect")?;
            threads();
            const SESSION: c_int = 0;
            let mut bus = Self {
                connection: std::ptr::null_mut(),
                new_call: library.get(c"dbus_message_new_method_call")?,
                start: library.get(c"dbus_message_iter_init_append")?,
                add: library.get(c"dbus_message_iter_append_basic")?,
                open: library.get(c"dbus_message_iter_open_container")?,
                close: library.get(c"dbus_message_iter_close_container")?,
                send: library.get(c"dbus_connection_send_with_reply_and_block")?,
                unref: library.get(c"dbus_message_unref")?,
                read: library.get(c"dbus_message_iter_init")?,
                kind: library.get(c"dbus_message_iter_get_arg_type")?,
                enter: library.get(c"dbus_message_iter_recurse")?,
                get: library.get(c"dbus_message_iter_get_basic")?,
                next: library.get(c"dbus_message_iter_next")?,
                end: library.get(c"dbus_connection_close")?,
                drop: library.get(c"dbus_connection_unref")?,
            };
            bus.connection = connect(SESSION, std::ptr::null_mut());
            if bus.connection.is_null() {
                std::mem::forget(bus);
                return None;
            }
            exit_with_it(bus.connection, 0);
            Some(bus)
        }
    }

    /// Calls a method of the service, and gives its answer to `take`. `None` if there is none.
    fn call<R>(
        &self,
        method: &CStr,
        write: impl FnOnce(&Self, &mut Iter),
        take: impl FnOnce(&Self, Message) -> R,
    ) -> Option<R> {
        // SAFETY: all of these get what dbus.h wants. Messages are given back once.
        unsafe {
            let call = (self.new_call)(
                c"org.freedesktop.Notifications".as_ptr(),
                c"/org/freedesktop/Notifications".as_ptr(),
                c"org.freedesktop.Notifications".as_ptr(),
                method.as_ptr(),
            );
            if call.is_null() {
                return None;
            }
            let mut iter: Iter = [0; 16];
            (self.start)(call, &raw mut iter);
            write(self, &mut iter);
            let answer = (self.send)(self.connection, call, PATIENCE, std::ptr::null_mut());
            (self.unref)(call);
            if answer.is_null() {
                return None;
            }
            let result = take(self, answer);
            (self.unref)(answer);
            Some(result)
        }
    }

    fn text(&self, iter: &mut Iter, text: &str) {
        let text = CString::new(text.replace('\0', "")).unwrap_or_default();
        let at = text.as_ptr();
        // SAFETY: the text is copied.
        unsafe { (self.add)(iter, STRING, (&raw const at).cast()) };
    }

    fn number<T>(&self, iter: &mut Iter, kind: c_int, number: T) {
        // SAFETY: `T` is the type that belongs to `kind`, and is copied.
        unsafe { (self.add)(iter, kind, (&raw const number).cast()) };
    }

    fn empty_array(&self, iter: &mut Iter, of: &CStr) {
        let mut inside: Iter = [0; 16];
        // SAFETY: what is opened is closed.
        unsafe {
            (self.open)(iter, ARRAY, of.as_ptr(), &raw mut inside);
            (self.close)(iter, &raw mut inside);
        }
    }

    /// Whether the service takes text for a kind of HTML.
    fn has_markup(&self) -> bool {
        let look = |bus: &Self, answer| {
            let (mut iter, mut inside): (Iter, Iter) = ([0; 16], [0; 16]);
            // SAFETY: types are checked before anything is read.
            unsafe {
                if (bus.read)(answer, &raw mut iter) == 0 || (bus.kind)(&raw mut iter) != ARRAY {
                    return false;
                }
                (bus.enter)(&raw mut iter, &raw mut inside);
                while (bus.kind)(&raw mut inside) == STRING {
                    let mut name: *const c_char = std::ptr::null();
                    (bus.get)(&raw mut inside, (&raw mut name).cast());
                    if CStr::from_ptr(name) == c"body-markup" {
                        return true;
                    }
                    (bus.next)(&raw mut inside);
                }
            }
            false
        };
        self.call(c"GetCapabilities", |_, _| {}, look)
            .unwrap_or(false)
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        // SAFETY: a private connection is closed by who opened it.
        unsafe {
            (self.end)(self.connection);
            (self.drop)(self.connection);
        }
    }
}

/// Whether the desktop has the service, or can start it.
#[cfg(feature = "terminal")]
pub(super) fn is_there() -> bool {
    Bus::connect().is_some_and(|bus| {
        let asked = bus.call(c"GetCapabilities", |_, _| {}, |_, _| ());
        asked.is_some()
    })
}

#[cfg(feature = "terminal")]
pub(super) fn take_back(number: u32) {
    if let Some(bus) = Bus::connect() {
        let write = |bus: &Bus, iter: &mut Iter| bus.number(iter, UINT32, number);
        bus.call(c"CloseNotification", write, |_, _| ());
    }
}

pub(super) fn notify(app: &str, title: &str, text: &str) -> bool {
    show(app, title, text).is_some()
}

/// Gives the number that the service has for it.
pub(super) fn show(app: &str, title: &str, text: &str) -> Option<u32> {
    let bus = Bus::connect()?;
    let text = if bus.has_markup() {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    } else {
        text.to_owned()
    };
    let write = |bus: &Bus, iter: &mut Iter| {
        bus.text(iter, app);
        bus.number(iter, UINT32, 0u32); // takes the place of no other
        bus.text(iter, ""); // icon
        bus.text(iter, title);
        bus.text(iter, &text);
        bus.empty_array(iter, c"s"); // actions
        bus.empty_array(iter, c"{sv}"); // hints
        bus.number(iter, INT32, -1i32); // goes away when the desktop wants
    };
    let number = |bus: &Bus, answer| {
        let (mut iter, mut number): (Iter, u32) = ([0; 16], 0);
        // SAFETY: the type is checked before it is read.
        unsafe {
            if (bus.read)(answer, &raw mut iter) != 0 && (bus.kind)(&raw mut iter) == UINT32 {
                (bus.get)(&raw mut iter, (&raw mut number).cast());
            }
        }
        number
    };
    // An error is an answer too, but one that `send` doesn't give.
    bus.call(c"Notify", write, number)
}
