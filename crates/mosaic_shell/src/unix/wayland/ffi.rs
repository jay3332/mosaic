//! libwayland-client, and a queue of messages in Rust's own types on top of it.
//!
//! The library is used rather than the protocol directly because GPU libraries want its objects.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::{CStr, c_char, c_int, c_void};

use super::protocol::{WL_CALLBACK, WL_REGISTRY, wl_registry};
use crate::platform::dl::{library, missing};
use crate::shell::Error;

/// `struct wl_message`.
#[repr(C)]
pub(super) struct Message {
    name: *const c_char,
    signature: *const c_char,
    types: *const *const Interface,
}

/// `struct wl_interface`.
#[repr(C)]
pub(super) struct Interface {
    name: *const c_char,
    pub(super) version: c_int,
    request_count: c_int,
    requests: *const Message,
    event_count: c_int,
    events: *const Message,
}

// SAFETY: both are only built from statics, by the constructors below, and never change.
unsafe impl Sync for Message {}
// SAFETY: as above.
unsafe impl Sync for Interface {}

/// The type of an argument that isn't an object, or one of a protocol that isn't used.
pub(super) const NONE: *const Interface = std::ptr::null();

impl Message {
    pub(super) const fn new(
        name: &'static CStr,
        signature: &'static CStr,
        types: &'static [*const Interface],
    ) -> Self {
        Self {
            name: name.as_ptr(),
            signature: signature.as_ptr(),
            types: types.as_ptr(),
        }
    }
}

impl Interface {
    pub(super) const fn new(
        name: &'static CStr,
        version: c_int,
        requests: &'static [Message],
        events: &'static [Message],
    ) -> Self {
        Self {
            name: name.as_ptr(),
            version,
            request_count: requests.len() as c_int,
            requests: requests.as_ptr(),
            event_count: events.len() as c_int,
            events: events.as_ptr(),
        }
    }

    pub(super) fn name(&self) -> &'static CStr {
        // SAFETY: only made from C strings that live as long as the program.
        unsafe { CStr::from_ptr(self.name) }
    }
}

/// `union wl_argument`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) union Argument {
    i: i32,
    u: u32,
    s: *const c_char,
    o: *mut c_void,
    a: *mut Array,
}

/// `struct wl_array`.
#[repr(C)]
struct Array {
    size: usize,
    alloc: usize,
    data: *mut c_void,
}

type Dispatcher =
    unsafe extern "C" fn(*const c_void, *mut c_void, u32, *const Message, *mut Argument) -> c_int;

library! {
    /// libwayland-client.
    Library [c"libwayland-client.so.0", c"libwayland-client.so"] {
        fn wl_display_connect(*const c_char) -> *mut c_void;
        fn wl_display_disconnect(*mut c_void);
        fn wl_display_get_fd(*mut c_void) -> c_int;
        fn wl_display_get_error(*mut c_void) -> c_int;
        fn wl_display_flush(*mut c_void) -> c_int;
        fn wl_display_roundtrip(*mut c_void) -> c_int;
        fn wl_display_prepare_read(*mut c_void) -> c_int;
        fn wl_display_read_events(*mut c_void) -> c_int;
        fn wl_display_dispatch_pending(*mut c_void) -> c_int;
        fn wl_proxy_marshal_array(*mut c_void, u32, *mut Argument);
        fn wl_proxy_marshal_array_constructor_versioned(*mut c_void, u32, *mut Argument, *const Interface, u32) -> *mut c_void;
        fn wl_proxy_add_dispatcher(*mut c_void, Dispatcher, *const c_void, *mut c_void) -> c_int;
        fn wl_proxy_get_version(*mut c_void) -> u32;
        fn wl_proxy_destroy(*mut c_void);
    }
}

/// An object of the protocol. Copying one doesn't create another: whoever destroys it must see to it that nobody uses it afterwards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Proxy(*mut c_void);

impl Proxy {
    /// The object as C libraries want it.
    pub(super) fn as_ptr(self) -> *mut c_void {
        self.0
    }
}

/// An argument of a request.
#[derive(Clone, Copy)]
pub(super) enum Arg<'a> {
    Int(i32),
    Uint(u32),
    Text(&'a CStr),
    Object(Proxy),
    /// No object, or no text.
    Null,
    /// The place of the new object.
    New,
}

/// An argument of an event.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Value {
    Number(u32),
    Text(Option<String>),
    Object(Option<Proxy>),
    New(Proxy),
    Bytes(Vec<u8>),
}

/// An event.
#[derive(Debug)]
pub(super) struct Incoming {
    /// The object it is about.
    pub(super) object: Proxy,
    /// What kind of object that is, as the address of its description.
    interface: *const Interface,
    pub(super) opcode: u32,
    values: Vec<Value>,
}

impl Incoming {
    pub(super) fn is(&self, interface: &'static Interface) -> bool {
        std::ptr::eq(self.interface, interface)
    }

    pub(super) fn uint(&self, i: usize) -> u32 {
        match self.values.get(i) {
            Some(Value::Number(v)) => *v,
            _ => 0,
        }
    }

    pub(super) fn int(&self, i: usize) -> i32 {
        self.uint(i) as i32
    }

    pub(super) fn fixed(&self, i: usize) -> f32 {
        (f64::from(self.int(i)) / 256.0) as f32
    }

    pub(super) fn object(&self, i: usize) -> Option<Proxy> {
        match self.values.get(i) {
            Some(Value::Object(object)) => *object,
            Some(Value::New(object)) => Some(*object),
            _ => None,
        }
    }

    pub(super) fn text(&self, i: usize) -> Option<&str> {
        match self.values.get(i) {
            Some(Value::Text(text)) => text.as_deref(),
            _ => None,
        }
    }

    /// The numbers in an array.
    pub(super) fn array(&self, i: usize) -> Vec<u32> {
        match self.values.get(i) {
            Some(Value::Bytes(bytes)) => bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| u32::from_ne_bytes(*b))
                .collect(),
            _ => Vec::new(),
        }
    }
}

type Queue = RefCell<VecDeque<Incoming>>;

/// Takes every event from the library into the queue.
///
/// # Safety
/// Only called by libwayland with what `Connection::listen` gave it.
unsafe extern "C" fn dispatch(
    interface: *const c_void,
    object: *mut c_void,
    opcode: u32,
    message: *const Message,
    arguments: *mut Argument,
) -> c_int {
    // SAFETY: the library passes one argument for each letter of the signature, of the type that the letter says. The user data that belongs to
    // `object` is the listener's.
    unsafe {
        let listener = &*interface.cast::<Listener>();
        let signature = CStr::from_ptr((*message).signature).to_bytes();
        let kinds = signature.iter().filter(|b| b.is_ascii_alphabetic());
        let mut values = Vec::with_capacity(signature.len());
        for (i, kind) in kinds.enumerate() {
            let argument = *arguments.add(i);
            values.push(match kind {
                b's' => Value::Text(
                    (!argument.s.is_null())
                        .then(|| CStr::from_ptr(argument.s).to_string_lossy().into_owned()),
                ),
                b'o' => Value::Object((!argument.o.is_null()).then_some(Proxy(argument.o))),
                b'n' => {
                    // Listen at once: its first events may already be waiting.
                    let kind = *(*message).types.add(i);
                    let object = Proxy(argument.o);
                    listener.connection.listen(object, kind);
                    Value::New(object)
                }
                b'a' => {
                    let array = argument.a.as_ref();
                    Value::Bytes(
                        array
                            .filter(|a| !a.data.is_null())
                            .map_or_else(Vec::new, |a| {
                                std::slice::from_raw_parts(a.data.cast::<u8>(), a.size).to_vec()
                            }),
                    )
                }
                _ => Value::Number(argument.u),
            });
        }
        listener.connection.queue.borrow_mut().push_back(Incoming {
            object: Proxy(object),
            interface: listener.interface,
            opcode,
            values,
        });
    }
    0
}

/// What `dispatch` needs to know about an object. There is one for each kind of object, which lives as long as the connection.
struct Listener {
    connection: &'static Shared,
    interface: *const Interface,
}

/// The parts that the library points to. They stay at their address and are never freed, because there is one connection in the life of a
/// program.
struct Shared {
    library: Library,
    queue: Queue,
    listeners: RefCell<Vec<&'static Listener>>,
}

impl Shared {
    /// # Safety
    /// `object` must be a new object of this kind.
    unsafe fn listen(&'static self, object: Proxy, interface: *const Interface) {
        let known = self
            .listeners
            .borrow()
            .iter()
            .copied()
            .find(|l| std::ptr::eq(l.interface, interface));
        let listener = known.unwrap_or_else(|| {
            let new: &'static Listener = Box::leak(Box::new(Listener {
                connection: self,
                interface,
            }));
            self.listeners.borrow_mut().push(new);
            new
        });
        let data: *const Listener = listener;
        // SAFETY: the listener lives for ever.
        unsafe {
            (self.library.wl_proxy_add_dispatcher)(
                object.0,
                dispatch,
                data.cast(),
                std::ptr::null_mut(),
            )
        };
    }
}

/// A connection to a Wayland server.
pub(super) struct Connection {
    shared: &'static Shared,
    pub(super) display: Proxy,
}

impl Connection {
    pub(super) fn open() -> Result<Self, Error> {
        let library = Library::load().ok_or_else(|| missing("libwayland-client"))?;
        // SAFETY: no name means the one in the environment.
        let display = unsafe { (library.wl_display_connect)(std::ptr::null()) };
        if display.is_null() {
            let name = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
            return Err(Error::new(format!(
                "can't connect to the Wayland server {name:?}"
            )));
        }
        Ok(Self {
            shared: Box::leak(Box::new(Shared {
                library,
                queue: Queue::default(),
                listeners: RefCell::default(),
            })),
            display: Proxy(display),
        })
    }

    /// Sends a request.
    pub(super) fn call(&self, object: Proxy, opcode: u32, args: &[Arg<'_>]) {
        let mut arguments = pack(args);
        // SAFETY: requests are written with the arguments that the protocol says; the library checks the signature when it writes them.
        unsafe {
            (self.shared.library.wl_proxy_marshal_array)(object.0, opcode, arguments.as_mut_ptr())
        };
    }

    /// Sends a request that makes an object, with the version of the object it is sent to.
    pub(super) fn create(
        &self,
        object: Proxy,
        opcode: u32,
        interface: &'static Interface,
        args: &[Arg<'_>],
    ) -> Proxy {
        let version = self.version(object);
        self.create_versioned(object, opcode, interface, version, args)
    }

    fn create_versioned(
        &self,
        object: Proxy,
        opcode: u32,
        interface: &'static Interface,
        version: u32,
        args: &[Arg<'_>],
    ) -> Proxy {
        let mut arguments = pack(args);
        // SAFETY: as in `call`. The result is null only when there is no memory.
        unsafe {
            let new = (self
                .shared
                .library
                .wl_proxy_marshal_array_constructor_versioned)(
                object.0,
                opcode,
                arguments.as_mut_ptr(),
                interface,
                version,
            );
            assert!(!new.is_null(), "out of memory");
            self.shared.listen(Proxy(new), interface);
            Proxy(new)
        }
    }

    pub(super) fn registry(&self) -> Proxy {
        const GET_REGISTRY: u32 = 1;
        self.create_versioned(self.display, GET_REGISTRY, &WL_REGISTRY, 1, &[Arg::New])
    }

    /// An object whose event comes when the server has handled everything until now.
    pub(super) fn sync(&self) -> Proxy {
        const SYNC: u32 = 0;
        self.create_versioned(self.display, SYNC, &WL_CALLBACK, 1, &[Arg::New])
    }

    /// Binds a global object, with the newest version that both sides know.
    pub(super) fn bind(
        &self,
        registry: Proxy,
        name: u32,
        interface: &'static Interface,
        version: u32,
    ) -> Proxy {
        let version = version.min(interface.version as u32);
        let args = [
            Arg::Uint(name),
            Arg::Text(interface.name()),
            Arg::Uint(version),
            Arg::New,
        ];
        self.create_versioned(registry, wl_registry::BIND, interface, version, &args)
    }

    pub(super) fn version(&self, object: Proxy) -> u32 {
        // SAFETY: the object exists.
        unsafe { (self.shared.library.wl_proxy_get_version)(object.0) }
    }

    /// Forgets an object, after its request for destruction if it has one. Its events that are still waiting are dropped.
    pub(super) fn destroy(&self, object: Proxy) {
        self.shared.queue.borrow_mut().retain(|e| {
            e.object != object || {
                self.close_descriptors(e);
                false
            }
        });
        // SAFETY: the caller doesn't use it again, and no event refers to it.
        unsafe { (self.shared.library.wl_proxy_destroy)(object.0) };
    }

    /// Sends the request for destruction and forgets the object.
    pub(super) fn end(&self, object: Proxy, opcode: u32) {
        self.call(object, opcode, &[]);
        self.destroy(object);
    }

    /// Files that came with an event nobody will read.
    fn close_descriptors(&self, event: &Incoming) {
        use super::protocol::{
            WL_DATA_SOURCE, WL_KEYBOARD, ZWP_PRIMARY_SELECTION_SOURCE_V1, wl_data_source,
            wl_keyboard, zwp_primary_selection_source_v1,
        };
        let fd = if event.is(&WL_KEYBOARD) && event.opcode == wl_keyboard::ON_KEYMAP
            || event.is(&WL_DATA_SOURCE) && event.opcode == wl_data_source::ON_SEND
            || event.is(&ZWP_PRIMARY_SELECTION_SOURCE_V1)
                && event.opcode == zwp_primary_selection_source_v1::ON_SEND
        {
            event.int(1)
        } else {
            return;
        };
        // SAFETY: the descriptor came with the event and belongs to nobody else.
        unsafe { libc::close(fd) };
    }

    pub(super) fn descriptor(&self) -> c_int {
        // SAFETY: the connection is open.
        unsafe { (self.shared.library.wl_display_get_fd)(self.display.0) }
    }

    /// Reads what has arrived without waiting. False when the connection is broken.
    pub(super) fn read(&self) -> bool {
        let (library, display) = (&self.shared.library, self.display.0);
        // SAFETY: the calls follow the documentation: what is waiting is dispatched before reading, and a successful preparation is followed by
        // reading.
        unsafe {
            while (library.wl_display_prepare_read)(display) != 0 {
                if (library.wl_display_dispatch_pending)(display) < 0 {
                    return false;
                }
            }
            (library.wl_display_read_events)(display) >= 0
                && (library.wl_display_dispatch_pending)(display) >= 0
        }
    }

    /// Waits until the server has answered everything sent before.
    pub(super) fn round_trip(&self) -> bool {
        // SAFETY: the connection is open.
        unsafe { (self.shared.library.wl_display_roundtrip)(self.display.0) >= 0 }
    }

    /// Sends what was requested. False when the server isn't reading fast enough and the rest has to wait.
    pub(super) fn flush(&self) -> bool {
        // SAFETY: the connection is open.
        let sent = unsafe { (self.shared.library.wl_display_flush)(self.display.0) };
        sent >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::WouldBlock
    }

    /// Why the connection broke.
    pub(super) fn error(&self) -> Error {
        // SAFETY: the connection is open.
        let code = unsafe { (self.shared.library.wl_display_get_error)(self.display.0) };
        let error = std::io::Error::from_raw_os_error(code);
        Error::new(format!(
            "the Wayland server has closed the connection: {error}"
        ))
    }

    pub(super) fn next(&self) -> Option<Incoming> {
        self.shared.queue.borrow_mut().pop_front()
    }

    /// Something from the first waiting event of an object, which stays where it is.
    pub(super) fn find<T>(&self, object: Proxy, get: impl Fn(&Incoming) -> Option<T>) -> Option<T> {
        let queue = self.shared.queue.borrow();
        queue.iter().filter(|e| e.object == object).find_map(get)
    }

    pub(super) fn has_events(&self) -> bool {
        !self.shared.queue.borrow().is_empty()
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        // SAFETY: nothing uses the connection any more. The library frees the objects with it.
        unsafe { (self.shared.library.wl_display_disconnect)(self.display.0) };
    }
}

fn pack(args: &[Arg<'_>]) -> [Argument; 8] {
    // Pointers first, so that all bytes are defined.
    let mut out = [Argument {
        o: std::ptr::null_mut(),
    }; 8];
    for (slot, arg) in out.iter_mut().zip(args) {
        match *arg {
            Arg::Int(v) => slot.i = v,
            Arg::Uint(v) => slot.u = v,
            Arg::Text(text) => slot.s = text.as_ptr(),
            Arg::Object(object) => slot.o = object.0,
            Arg::Null | Arg::New => {}
        }
    }
    out
}

library! {
    /// libwayland-cursor, for servers that leave drawing the pointer to programs.
    Cursors [c"libwayland-cursor.so.0", c"libwayland-cursor.so"] {
        fn wl_cursor_theme_load(*const c_char, c_int, *mut c_void) -> *mut c_void;
        fn wl_cursor_theme_get_cursor(*mut c_void, *const c_char) -> *mut CursorShape;
        fn wl_cursor_image_get_buffer(*mut CursorImage) -> *mut c_void;
        fn wl_cursor_theme_destroy(*mut c_void);
    }
}

/// `struct wl_cursor`.
#[repr(C)]
pub(super) struct CursorShape {
    pub(super) image_count: u32,
    pub(super) images: *mut *mut CursorImage,
    name: *mut c_char,
}

/// `struct wl_cursor_image`.
#[repr(C)]
pub(super) struct CursorImage {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) hotspot_x: u32,
    pub(super) hotspot_y: u32,
    delay: u32,
}

/// Makes an object out of a pointer from libwayland-cursor.
///
/// # Safety
/// `object` must be an object of the same connection.
pub(super) unsafe fn foreign(object: *mut c_void) -> Proxy {
    Proxy(object)
}
