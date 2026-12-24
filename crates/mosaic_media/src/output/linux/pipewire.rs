//! PipeWire without the interface of PulseAudio.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};

use crate::linux::dl::library;
use crate::output::{Device, Fill, Moment};
use crate::play::Frame;

/// The server changes it if its devices have another one.
const RATE: u32 = 48000;
const OUTPUT: c_int = 1;
const ANY: u32 = u32::MAX;
/// Connect to a device, give memory that can be written, and ask from the thread that sounds.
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

#[repr(C)]
#[derive(Default)]
struct Time {
    now: i64,
    rate: [u32; 2],
    ticks: u64,
    delay: i64,
    queued: u64,
    buffered: u64,
    buffers: [u32; 2],
    size: u64,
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
        fn pw_stream_get_time_n(*mut c_void, *mut Time, usize) -> c_int;
    }
}

struct Stream {
    pipewire: &'static PipeWire,
    thread: *mut c_void,
    stream: *mut c_void,
    asked: *mut Asked,
    is_heard: Arc<AtomicBool>,
    state: Arc<AtomicI32>,
}

// SAFETY: the library allows any thread to use these while it holds the lock of the loop.
unsafe impl Send for Stream {}

/// What the threads of the library need.
struct Asked {
    pipewire: &'static PipeWire,
    events: Events,
    stream: *mut c_void,
    fill: Fill,
    /// Whether it was asked for anything yet.
    is_heard: Arc<AtomicBool>,
    state: Arc<AtomicI32>,
}

unsafe extern "C" fn state_changed(asked: *mut c_void, _: c_int, state: c_int, _: *const c_char) {
    // SAFETY: this was given with the function, and lives until the stream is gone. Only an atomic is looked at.
    let stored = unsafe { &(*asked.cast::<Asked>()).state };
    stored.store(state, Ordering::Relaxed);
}

/// Fills one buffer.
unsafe extern "C" fn process(asked: *mut c_void) {
    // SAFETY: this was given with the function, and lives until the stream is gone. Of these fields, only this thread changes
    // any.
    let (pipewire, stream, fill, is_heard) = unsafe {
        let asked = asked.cast::<Asked>();
        (
            (*asked).pipewire,
            (*asked).stream,
            &mut (*asked).fill,
            &(*asked).is_heard,
        )
    };
    is_heard.store(true, Ordering::Relaxed);
    // SAFETY: the stream lives, and the library waits until this function is done.
    unsafe {
        let buffer = (pipewire.pw_stream_dequeue_buffer)(stream);
        if buffer.is_null() {
            return;
        }
        let content = (*buffer).buffer;
        if (*content).datas > 0 && !(*(*content).data).place.is_null() {
            let data = (*content).data;
            let room = (*data).size as usize / size_of::<Frame>();
            let wanted = usize::try_from((*buffer).requested).unwrap_or(0);
            let count = if wanted == 0 {
                room.min(1024)
            } else {
                room.min(wanted)
            };
            let mut time = Time::default();
            (pipewire.pw_stream_get_time_n)(stream, &mut time, size_of::<Time>());
            let [part, whole] = time.rate.map(u64::from);
            let delay = u64::try_from(time.delay).unwrap_or(0) * part * u64::from(RATE);
            let latency = delay.checked_div(whole).unwrap_or(0) + time.buffered;
            (*data).place.write_bytes(0, count * size_of::<Frame>());
            let frames = std::slice::from_raw_parts_mut((*data).place.cast::<Frame>(), count);
            fill(
                frames,
                Moment {
                    rate: RATE,
                    latency: latency as u32,
                    can_wait: false,
                },
            );
            let chunk = (*data).chunk;
            (*chunk).offset = 0;
            (*chunk).stride = size_of::<Frame>() as i32;
            (*chunk).size = (count * size_of::<Frame>()) as u32;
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
    0x1_0004, 0, 4, 4, 2, 0,
    // Left in front, right in front.
    0x1_0005, 0, 16, 13, 4, 3, 3, 4,
];

/// The object begins at a multiple of eight.
#[repr(align(8))]
struct Aligned([u32; 42]);

impl Stream {
    fn open(pipewire: &'static PipeWire, name: &str, fill: impl FnOnce() -> Fill) -> Option<Self> {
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
            is_heard: Arc::default(),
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
            fill: fill(),
            is_heard: Arc::clone(&this.is_heard),
            state: Arc::clone(&this.state),
        }));
        let properties: &CStr =
            c"media.type=Audio media.category=Playback media.role=Music node.latency=1024/48000";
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
            if (pipewire.pw_stream_connect)(this.stream, OUTPUT, ANY, FLAGS, &format, 1) < 0
                || (pipewire.pw_thread_loop_start)(thread) < 0
            {
                return None;
            }
        }
        // A server that only has screens and cameras takes the stream, but never asks for anything.
        let start = Instant::now();
        while !this.is_heard.load(Ordering::Relaxed) {
            if this.is_lost() || start.elapsed() > Duration::from_secs(1) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Some(this)
    }
}

impl Device for Stream {
    fn rate(&self) -> u32 {
        RATE
    }

    fn is_lost(&self) -> bool {
        matches!(self.state.load(Ordering::Relaxed), ERROR | UNCONNECTED)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let pipewire = self.pipewire;
        // SAFETY: the stream goes while its thread can't use it, then the thread, and then what both have used.
        unsafe {
            if !self.stream.is_null() {
                (pipewire.pw_thread_loop_lock)(self.thread);
                (pipewire.pw_stream_destroy)(self.stream);
                (pipewire.pw_thread_loop_unlock)(self.thread);
            }
            (pipewire.pw_thread_loop_stop)(self.thread);
            (pipewire.pw_thread_loop_destroy)(self.thread);
            drop(Box::from_raw(self.asked));
        }
    }
}

pub(super) fn open(name: &str, fill: impl FnOnce() -> Fill) -> Option<Box<dyn Device>> {
    Some(Box::new(Stream::open(PipeWire::get()?, name, fill)?))
}
