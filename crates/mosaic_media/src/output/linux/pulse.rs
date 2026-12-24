//! PulseAudio, and what takes its place on systems with PipeWire. The server itself moves the sound when the person chooses
//! another device.

use std::ffi::{CString, c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use crate::linux::dl::library;
use crate::output::{Device, Fill, Moment};
use crate::play::Frame;

#[repr(C)]
struct SampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct BufferAttributes {
    longest: u32,
    target: u32,
    before_start: u32,
    request: u32,
    /// Only for recording.
    fragment: u32,
}

/// 32-bit floats in the order of this machine.
const FLOAT: c_int = if cfg!(target_endian = "little") { 5 } else { 6 };
const CONTEXT_READY: c_int = 4;
const STREAM_READY: c_int = 2;
/// Time is estimated between two looks at the device, the buffers are chosen for the latency, and the rate is that of the
/// device.
const FLAGS: c_int = 0x2 | 0x8 | 0x2000 | 0x80;
/// The server decides.
const DEFAULT: u32 = u32::MAX;

library! {
    Pulse c"libpulse.so.0" {
        fn pa_threaded_mainloop_new() -> *mut c_void;
        fn pa_threaded_mainloop_free(*mut c_void);
        fn pa_threaded_mainloop_start(*mut c_void) -> c_int;
        fn pa_threaded_mainloop_stop(*mut c_void);
        fn pa_threaded_mainloop_lock(*mut c_void);
        fn pa_threaded_mainloop_unlock(*mut c_void);
        fn pa_threaded_mainloop_get_api(*mut c_void) -> *mut c_void;
        fn pa_context_new(*mut c_void, *const c_char) -> *mut c_void;
        fn pa_context_connect(*mut c_void, *const c_char, c_int, *const c_void) -> c_int;
        fn pa_context_get_state(*mut c_void) -> c_int;
        fn pa_context_disconnect(*mut c_void);
        fn pa_context_unref(*mut c_void);
        fn pa_stream_new(*mut c_void, *const c_char, *const SampleSpec, *const c_void) -> *mut c_void;
        fn pa_stream_connect_playback(*mut c_void, *const c_char, *const BufferAttributes, c_int, *const c_void, *mut c_void) -> c_int;
        fn pa_stream_set_write_callback(*mut c_void, Option<unsafe extern "C" fn(*mut c_void, usize, *mut c_void)>, *mut c_void);
        fn pa_stream_get_state(*mut c_void) -> c_int;
        fn pa_stream_get_sample_spec(*mut c_void) -> *const SampleSpec;
        fn pa_stream_get_latency(*mut c_void, *mut u64, *mut c_int) -> c_int;
        fn pa_stream_begin_write(*mut c_void, *mut *mut c_void, *mut usize) -> c_int;
        fn pa_stream_write(*mut c_void, *const c_void, usize, Option<unsafe extern "C" fn(*mut c_void)>, i64, c_int) -> c_int;
        fn pa_stream_disconnect(*mut c_void) -> c_int;
        fn pa_stream_unref(*mut c_void);
    }
}

/// A connection to the server, with a thread of the library that speaks to it.
struct Connection {
    pulse: &'static Pulse,
    thread: *mut c_void,
    context: *mut c_void,
    stream: *mut c_void,
    asked: *mut Asked,
    rate: u32,
}

// SAFETY: the library allows any thread to use these while it holds the lock of the mainloop.
unsafe impl Send for Connection {}

/// What the thread of the library needs when it wants more.
struct Asked {
    pulse: &'static Pulse,
    fill: Fill,
}

/// Writes as much as the server wants.
unsafe extern "C" fn write(stream: *mut c_void, bytes: usize, asked: *mut c_void) {
    // SAFETY: this was given with the function, and lives until the function is taken away. Only this thread uses it.
    let Asked { pulse, fill } = unsafe { &mut *asked.cast::<Asked>() };
    // SAFETY: the stream lives while its functions are called.
    let rate = unsafe { (*(pulse.pa_stream_get_sample_spec)(stream)).rate };
    let mut rest = bytes / size_of::<Frame>();
    while rest > 0 {
        let (mut place, mut room) = (null_mut(), rest * size_of::<Frame>());
        let (mut time, mut is_negative) = (0, 0);
        // SAFETY: all pointers are valid, and the stream lives.
        let is_ready = unsafe {
            // Without an answer from the server yet, the time stays 0.
            (pulse.pa_stream_get_latency)(stream, &mut time, &mut is_negative);
            (pulse.pa_stream_begin_write)(stream, &mut place, &mut room) == 0 && !place.is_null()
        };
        let count = (room / size_of::<Frame>()).min(rest);
        if !is_ready || count == 0 {
            return;
        }
        let latency = if is_negative == 0 {
            time * u64::from(rate) / 1_000_000
        } else {
            0
        };
        // SAFETY: the library gave room for so many bytes, for samples of four bytes each, and nobody else uses it.
        let frames = unsafe {
            place.write_bytes(0, count * size_of::<Frame>());
            std::slice::from_raw_parts_mut(place.cast::<Frame>(), count)
        };
        fill(
            frames,
            Moment {
                rate,
                latency: latency as u32,
                can_wait: false,
            },
        );
        // SAFETY: these are the place and the size that the library gave.
        if unsafe { (pulse.pa_stream_write)(stream, place, count * size_of::<Frame>(), None, 0, 0) }
            != 0
        {
            return;
        }
        rest -= count;
    }
}

impl Connection {
    fn open(pulse: &'static Pulse, name: &str, fill: impl FnOnce() -> Fill) -> Option<Self> {
        let name = CString::new(name).unwrap_or_default();
        // SAFETY: this only makes an object.
        let thread = unsafe { (pulse.pa_threaded_mainloop_new)() };
        if thread.is_null() {
            return None;
        }
        let mut this = Self {
            pulse,
            thread,
            context: null_mut(),
            stream: null_mut(),
            asked: null_mut(),
            rate: 48000,
        };
        // SAFETY: the thread doesn't run yet, so nobody else uses these.
        unsafe {
            this.context =
                (pulse.pa_context_new)((pulse.pa_threaded_mainloop_get_api)(thread), name.as_ptr());
            if this.context.is_null()
                || (pulse.pa_context_connect)(this.context, null(), 0, null()) < 0
                || (pulse.pa_threaded_mainloop_start)(thread) < 0
            {
                return None;
            }
        }
        // SAFETY: the context lives, and the lock is held.
        this.wait(CONTEXT_READY, |this| unsafe {
            (pulse.pa_context_get_state)(this.context)
        })?;

        let specification = SampleSpec {
            format: FLOAT,
            rate: 48000,
            channels: 2,
        };
        // 40 ms ahead, in two halves: short enough for a click, and long enough for a busy computer.
        let bytes = |milliseconds: u32| 48 * milliseconds * size_of::<Frame>() as u32;
        let attributes = BufferAttributes {
            longest: DEFAULT,
            target: bytes(40),
            before_start: DEFAULT,
            request: bytes(20),
            fragment: DEFAULT,
        };
        this.lock();
        // SAFETY: everything lives, the lock is held, and what is given to the function is freed only after it was taken away.
        let is_connected = unsafe {
            this.stream =
                (pulse.pa_stream_new)(this.context, name.as_ptr(), &specification, null());
            !this.stream.is_null() && {
                this.asked = Box::into_raw(Box::new(Asked {
                    pulse,
                    fill: fill(),
                }));
                (pulse.pa_stream_set_write_callback)(this.stream, Some(write), this.asked.cast());
                (pulse.pa_stream_connect_playback)(
                    this.stream,
                    null(),
                    &attributes,
                    FLAGS,
                    null(),
                    null_mut(),
                ) == 0
            }
        };
        this.unlock();
        if !is_connected {
            return None;
        }
        // SAFETY: the stream lives, and the lock is held.
        this.wait(STREAM_READY, |this| unsafe {
            (pulse.pa_stream_get_state)(this.stream)
        })?;
        this.lock();
        // SAFETY: the same.
        this.rate = unsafe { (*(pulse.pa_stream_get_sample_spec)(this.stream)).rate };
        this.unlock();
        Some(this)
    }

    /// Waits for a state, and gives up when it goes past it or takes seconds.
    fn wait(&self, wanted: c_int, state: impl Fn(&Self) -> c_int) -> Option<()> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            self.lock();
            let state = state(self);
            self.unlock();
            if state == wanted {
                return Some(());
            }
            if state > wanted {
                return None;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        None
    }

    fn lock(&self) {
        // SAFETY: the object lives, and this isn't its own thread.
        unsafe { (self.pulse.pa_threaded_mainloop_lock)(self.thread) }
    }

    fn unlock(&self) {
        // SAFETY: the lock is held by this thread.
        unsafe { (self.pulse.pa_threaded_mainloop_unlock)(self.thread) }
    }
}

impl Device for Connection {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn is_lost(&self) -> bool {
        self.lock();
        // SAFETY: both live, and the lock is held.
        let states = unsafe {
            (
                (self.pulse.pa_context_get_state)(self.context),
                (self.pulse.pa_stream_get_state)(self.stream),
            )
        };
        self.unlock();
        states != (CONTEXT_READY, STREAM_READY)
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let pulse = self.pulse;
        self.lock();
        // SAFETY: the lock is held, and nothing is used after it was given back.
        unsafe {
            if !self.stream.is_null() {
                (pulse.pa_stream_set_write_callback)(self.stream, None, null_mut());
                (pulse.pa_stream_disconnect)(self.stream);
                (pulse.pa_stream_unref)(self.stream);
            }
            if !self.context.is_null() {
                (pulse.pa_context_disconnect)(self.context);
                (pulse.pa_context_unref)(self.context);
            }
        }
        self.unlock();
        // SAFETY: the thread ends first, so nobody calls anything after this.
        unsafe {
            (pulse.pa_threaded_mainloop_stop)(self.thread);
            (pulse.pa_threaded_mainloop_free)(self.thread);
            if !self.asked.is_null() {
                drop(Box::from_raw(self.asked));
            }
        }
    }
}

pub(super) fn open(name: &str, fill: impl FnOnce() -> Fill) -> Option<Box<dyn Device>> {
    Some(Box::new(Connection::open(Pulse::get()?, name, fill)?))
}
