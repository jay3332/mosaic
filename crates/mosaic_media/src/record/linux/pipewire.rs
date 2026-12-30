//! PipeWire without the interface of PulseAudio.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};

use super::super::{Device, RATE, Refusal, Take};
use crate::dl::library;

const INPUT: c_int = 0;
const ANY: u32 = u32::MAX;
/// Connect to a device, give memory that can be read, and ask from the thread that sounds.
const FLAGS: c_int = 1 | 4 | 16;
const ERROR: c_int = -1;
const UNCONNECTED: c_int = 0;

/// Where the functions are that the library calls.
#[repr(C)]
struct Events {
    version: u32,
    destroy: Option<unsafe extern "C" fn(*mut c_void)>,
    state_changed: Option<unsafe extern "C" fn(*mut c_void, c_int, c_int, *const c_char)>,
    control_info: Option<unsafe extern "C" fn()>,
    io_changed: Option<unsafe extern "C" fn()>,
    param_changed: Option<unsafe extern "C" fn()>,
    add_buffer: Option<unsafe extern "C" fn()>,
    remove_buffer: Option<unsafe extern "C" fn()>,
    process: Option<unsafe extern "C" fn(*mut c_void)>,
    drained: Option<unsafe extern "C" fn()>,
    command: Option<unsafe extern "C" fn()>,
    trigger_done: Option<unsafe extern "C" fn()>,
}

#[repr(C)]
struct StreamBuffer {
    buffer: *mut Buffer,
    user: *mut c_void,
    size: u64,
    requested: u64,
}

#[repr(C)]
struct Buffer {
    metas: u32,
    datas: u32,
    meta: *mut c_void,
    data: *mut Data,
}

#[repr(C)]
struct Data {
    kind: u32,
    flags: u32,
    file: i64,
    offset: u32,
    size: u32,
    place: *mut c_void,
    chunk: *mut Chunk,
}

#[repr(C)]
struct Chunk {
    offset: u32,
    size: u32,
    stride: i32,
    flags: i32,
}

library! {
    PipeWire c"libpipewire-0.3.so.0" {
        fn pw_init(*mut c_int, *mut c_void);
        fn pw_thread_loop_new(*const c_char, *const c_void) -> *mut c_void;
        fn pw_thread_loop_destroy(*mut c_void);
        fn pw_thread_loop_start(*mut c_void) -> c_int;
        fn pw_thread_loop_stop(*mut c_void);
        fn pw_thread_loop_lock(*mut c_void);
        fn pw_thread_loop_unlock(*mut c_void);
        fn pw_thread_loop_get_loop(*mut c_void) -> *mut c_void;
        fn pw_properties_new_string(*const c_char) -> *mut c_void;
        fn pw_properties_set(*mut c_void, *const c_char, *const c_char) -> c_int;
        fn pw_stream_new_simple(*mut c_void, *const c_char, *mut c_void, *const Events, *mut c_void) -> *mut c_void;
        fn pw_stream_connect(*mut c_void, c_int, u32, c_int, *const *const u32, u32) -> c_int;
        fn pw_stream_destroy(*mut c_void);
        fn pw_stream_dequeue_buffer(*mut c_void) -> *mut StreamBuffer;
        fn pw_stream_queue_buffer(*mut c_void, *mut StreamBuffer) -> c_int;
    }
}

struct Stream {
    pipewire: &'static PipeWire,
    thread: *mut c_void,
    stream: *mut c_void,
    asked: *mut Asked,
    has_begun: Arc<AtomicBool>,
    state: Arc<AtomicI32>,
}

// SAFETY: the library allows any thread to use these while it holds the lock of the loop.
unsafe impl Send for Stream {}

/// What the threads of the library need.
struct Asked {
    pipewire: &'static PipeWire,
    events: Events,
    stream: *mut c_void,
    /// Empty once somebody else has it.
    take: Option<Take>,
    /// Whether anything has come yet.
    has_begun: Arc<AtomicBool>,
    state: Arc<AtomicI32>,
}

unsafe extern "C" fn state_changed(asked: *mut c_void, _: c_int, state: c_int, _: *const c_char) {
    // SAFETY: this was given with the function, and lives until the stream is gone. Only an atomic is looked at.
    let stored = unsafe { &(*asked.cast::<Asked>()).state };
    stored.store(state, Ordering::Relaxed);
}

/// Takes one buffer.
unsafe extern "C" fn process(asked: *mut c_void) {
    // SAFETY: this was given with the function, and lives until the stream is gone. Of these fields, only this thread changes
    // any while the stream is there. The library waits until this function is done, and the memory has as much as the chunk says.
    unsafe {
        let asked = asked.cast::<Asked>();
        let (pipewire, stream) = ((*asked).pipewire, (*asked).stream);
        (*asked).has_begun.store(true, Ordering::Relaxed);
        let buffer = (pipewire.pw_stream_dequeue_buffer)(stream);
        if buffer.is_null() {
            return;
        }
        let content = (*buffer).buffer;
        let data = (*content).data;
        if (*content).datas > 0 && !(*data).place.is_null() && !(*data).chunk.is_null() {
            let (from, size) = ((*(*data).chunk).offset, (*(*data).chunk).size);
            let from = from.min((*data).size);
            let size = size.min((*data).size - from);
            let place = (*data).place.cast::<u8>().add(from as usize).cast::<f32>();
            if place.is_aligned()
                && let Some(take) = &mut (*asked).take
            {
                take(std::slice::from_raw_parts(
                    place,
                    size as usize / size_of::<f32>(),
                ));
            }
        }
        (pipewire.pw_stream_queue_buffer)(stream, buffer);
    }
}

/// The format in the way of the library: an object of type "format" with a list of numbers, each with its length and type.
#[rustfmt::skip]
const FORMAT: [u32; 42] = [
    160, 15, 0x4_0003, 3,
    // Sound, as it is.
    1, 0, 4, 3, 1, 0,
    2, 0, 4, 3, 1, 0,
    // 32-bit floats in the order of this machine.
    0x1_0001, 0, 4, 3, if cfg!(target_endian = "little") { 283 } else { 284 }, 0,
    0x1_0003, 0, 4, 4, RATE, 0,
    0x1_0004, 0, 4, 4, 1, 0,
    // One in the middle.
    0x1_0005, 0, 12, 13, 4, 3, 2, 0,
];

/// The object begins at a multiple of eight.
#[repr(align(8))]
struct Aligned([u32; 42]);

impl Stream {
    fn open(pipewire: &'static PipeWire, name: &str, take: &mut Option<Take>) -> Option<Self> {
        let name = CString::new(name).unwrap_or_default();
        // SAFETY: it may be called more than once, and nothing is an allowed argument.
        unsafe { (pipewire.pw_init)(null_mut(), null_mut()) };
        // SAFETY: this only makes an object.
        let thread = unsafe { (pipewire.pw_thread_loop_new)(c"sound".as_ptr(), std::ptr::null()) };
        if thread.is_null() {
            return None;
        }
        let mut this = Self {
            pipewire,
            thread,
            stream: null_mut(),
            asked: null_mut(),
            has_begun: Arc::default(),
            state: Arc::new(AtomicI32::new(UNCONNECTED + 1)),
        };
        let events = Events {
            version: 2,
            destroy: None,
            state_changed: Some(state_changed),
            control_info: None,
            io_changed: None,
            param_changed: None,
            add_buffer: None,
            remove_buffer: None,
            process: Some(process),
            drained: None,
            command: None,
            trigger_done: None,
        };
        this.asked = Box::into_raw(Box::new(Asked {
            pipewire,
            events,
            stream: null_mut(),
            take: take.take(),
            has_begun: Arc::clone(&this.has_begun),
            state: Arc::clone(&this.state),
        }));
        let properties: &CStr =
            c"media.type=Audio media.category=Capture media.role=Communication node.latency=480/24000";
        let format = Aligned(FORMAT);
        // SAFETY: the thread doesn't run yet, so nobody else uses these. What is given to the functions lives until the stream
        // is gone, and the stream takes the properties.
        unsafe {
            let properties = (pipewire.pw_properties_new_string)(properties.as_ptr());
            if properties.is_null() {
                return None;
            }
            for key in [c"application.name", c"node.name", c"media.name"] {
                (pipewire.pw_properties_set)(properties, key.as_ptr(), name.as_ptr());
            }
            let events = &raw const (*this.asked).events;
            let main = (pipewire.pw_thread_loop_get_loop)(thread);
            this.stream = (pipewire.pw_stream_new_simple)(
                main,
                name.as_ptr(),
                properties,
                events,
                this.asked.cast(),
            );
            if this.stream.is_null() {
                return None;
            }
            (*this.asked).stream = this.stream;
            let format = format.0.as_ptr();
            if (pipewire.pw_stream_connect)(this.stream, INPUT, ANY, FLAGS, &format, 1) < 0
                || (pipewire.pw_thread_loop_start)(thread) < 0
            {
                *take = this.close();
                return None;
            }
        }
        // A server that only has screens and cameras takes the stream, but never gives anything.
        let start = Instant::now();
        while !this.has_begun.load(Ordering::Relaxed) {
            if this.is_lost() || start.elapsed() > Duration::from_secs(1) {
                *take = this.close();
                return None;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Some(this)
    }
}

impl Device for Stream {
    fn is_lost(&self) -> bool {
        matches!(self.state.load(Ordering::Relaxed), ERROR | UNCONNECTED)
    }
}

impl Stream {
    /// Ends it, and gives back who takes the samples.
    fn close(&mut self) -> Option<Take> {
        let (pipewire, asked) = (
            self.pipewire,
            std::mem::replace(&mut self.asked, null_mut()),
        );
        if asked.is_null() {
            return None;
        }
        // SAFETY: the stream goes while its thread can't use it, then the thread, and then what both have used.
        unsafe {
            if !self.stream.is_null() {
                (pipewire.pw_thread_loop_lock)(self.thread);
                (pipewire.pw_stream_destroy)(self.stream);
                (pipewire.pw_thread_loop_unlock)(self.thread);
            }
            (pipewire.pw_thread_loop_stop)(self.thread);
            (pipewire.pw_thread_loop_destroy)(self.thread);
            Box::from_raw(asked).take
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.close();
    }
}

/// Gives `take` back if there is no server, or one that has no microphone.
pub(super) fn open(name: &str, take: Take) -> Result<Result<Box<dyn Device>, Refusal>, Take> {
    let mut take = Some(take);
    let opened = PipeWire::get().and_then(|library| Stream::open(library, name, &mut take));
    match (opened, take) {
        (Some(stream), _) => Ok(Ok(Box::new(stream))),
        (None, Some(take)) => Err(take),
        (None, None) => Ok(Err(Refusal::NotFound)),
    }
}
