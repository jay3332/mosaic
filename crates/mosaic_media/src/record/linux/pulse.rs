//! PulseAudio, and what takes its place on systems with PipeWire.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use super::super::{Device, RATE, Refusal, Take};
use crate::dl::library;

#[repr(C)]
struct SampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct BufferAttributes {
    longest: u32,
    /// The next three are only for playing.
    target: u32,
    before_start: u32,
    request: u32,
    fragment: u32,
}

/// 32-bit floats in the order of this machine.
const FLOAT: c_int = if cfg!(target_endian = "little") { 5 } else { 6 };
const CONTEXT_READY: c_int = 4;
const STREAM_READY: c_int = 2;
/// The buffers are chosen for the latency.
const FLAGS: c_int = 0x2000;
/// The server decides.
const DEFAULT: u32 = u32::MAX;
const DENIED: c_int = 1;
const NO_ENTITY: c_int = 5;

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
        fn pa_context_errno(*mut c_void) -> c_int;
        fn pa_context_disconnect(*mut c_void);
        fn pa_context_unref(*mut c_void);
        fn pa_stream_new(*mut c_void, *const c_char, *const SampleSpec, *const c_void) -> *mut c_void;
        fn pa_stream_connect_record(*mut c_void, *const c_char, *const BufferAttributes, c_int) -> c_int;
        fn pa_stream_set_read_callback(*mut c_void, Option<unsafe extern "C" fn(*mut c_void, usize, *mut c_void)>, *mut c_void);
        fn pa_stream_get_state(*mut c_void) -> c_int;
        fn pa_stream_get_device_name(*mut c_void) -> *const c_char;
        fn pa_stream_peek(*mut c_void, *mut *const c_void, *mut usize) -> c_int;
        fn pa_stream_drop(*mut c_void) -> c_int;
        fn pa_stream_disconnect(*mut c_void) -> c_int;
        fn pa_stream_unref(*mut c_void);
        fn pa_strerror(c_int) -> *const c_char;
    }
}

/// What the thread of the library needs when something was heard.
struct Heard {
    pulse: &'static Pulse,
    take: Take,
}

/// Takes all that the server has.
unsafe extern "C" fn read(stream: *mut c_void, _: usize, heard: *mut c_void) {
    // SAFETY: this was given with the function, and lives until the function is taken away. Only this thread uses it.
    let Heard { pulse, take } = unsafe { &mut *heard.cast::<Heard>() };
    loop {
        let (mut place, mut size) = (null(), 0);
        // SAFETY: the pointers are valid, and the stream lives.
        if unsafe { (pulse.pa_stream_peek)(stream, &mut place, &mut size) } < 0 || size == 0 {
            return;
        }
        let count = size / size_of::<f32>();
        if place.is_null() {
            // The server has lost so much.
            take(&vec![0.0; count]);
        } else {
            // SAFETY: the library gave so many bytes, which are samples of four bytes each and stay until they are dropped.
            take(unsafe { std::slice::from_raw_parts(place.cast::<f32>(), count) });
        }
        // SAFETY: something was looked at.
        unsafe { (pulse.pa_stream_drop)(stream) };
    }
}

/// A connection to the server, with a thread of the library that speaks to it.
struct Connection {
    pulse: &'static Pulse,
    thread: *mut c_void,
    context: *mut c_void,
    stream: *mut c_void,
    heard: *mut Heard,
}

impl Connection {
    /// The connection to the server, or nothing if there is none.
    fn new(pulse: &'static Pulse, name: &CStr) -> Option<Self> {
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
            heard: null_mut(),
        };
        // SAFETY: the thread doesn't run yet, so nobody else uses these.
        unsafe {
            this.context =
                (pulse.pa_context_new)((pulse.pa_threaded_mainloop_get_api)(thread), name.as_ptr());
            // 1: nobody starts a server for this.
            if this.context.is_null()
                || (pulse.pa_context_connect)(this.context, null(), 1, null()) < 0
                || (pulse.pa_threaded_mainloop_start)(thread) < 0
            {
                return None;
            }
        }
        // SAFETY: the context lives, and the lock is held.
        let state = |this: &Self| unsafe { (pulse.pa_context_get_state)(this.context) };
        this.wait(CONTEXT_READY, state).then_some(this)
    }

    fn listen(&mut self, name: &CStr, take: Take) -> Result<(), Refusal> {
        let pulse = self.pulse;
        let specification = SampleSpec {
            format: FLOAT,
            rate: RATE,
            channels: 1,
        };
        let attributes = BufferAttributes {
            longest: DEFAULT,
            target: DEFAULT,
            before_start: DEFAULT,
            request: DEFAULT,
            // 20 ms at once.
            fragment: RATE / 50 * size_of::<f32>() as u32,
        };
        self.lock();
        // SAFETY: everything lives, the lock is held, and what is given to the function is freed only after it was taken away.
        let is_connected = unsafe {
            self.stream =
                (pulse.pa_stream_new)(self.context, name.as_ptr(), &specification, null());
            !self.stream.is_null() && {
                self.heard = Box::into_raw(Box::new(Heard { pulse, take }));
                (pulse.pa_stream_set_read_callback)(self.stream, Some(read), self.heard.cast());
                (pulse.pa_stream_connect_record)(self.stream, null(), &attributes, FLAGS) == 0
            }
        };
        self.unlock();
        // SAFETY: the stream lives, and the lock is held.
        let state = |this: &Self| unsafe { (pulse.pa_stream_get_state)(this.stream) };
        if !is_connected || !self.wait(STREAM_READY, state) {
            return Err(self.why());
        }
        self.lock();
        // Without a microphone, some servers give what the loudspeakers play. SAFETY: the stream lives, and so does its text while the lock is held.
        let is_output = unsafe {
            let device = (pulse.pa_stream_get_device_name)(self.stream);
            !device.is_null() && CStr::from_ptr(device).to_bytes().ends_with(b".monitor")
        };
        self.unlock();
        if is_output {
            Err(Refusal::NotFound)
        } else {
            Ok(())
        }
    }

    /// Why the last thing didn't work.
    fn why(&self) -> Refusal {
        self.lock();
        // SAFETY: the context lives, the lock is held, and the text is one of the library.
        let (number, text) = unsafe {
            let number = (self.pulse.pa_context_errno)(self.context);
            (number, (self.pulse.pa_strerror)(number))
        };
        self.unlock();
        match number {
            DENIED => Refusal::Refused,
            NO_ENTITY => Refusal::NotFound,
            _ if text.is_null() => Refusal::Failed(String::new()),
            // SAFETY: it is a C string.
            _ => Refusal::Failed(
                unsafe { CStr::from_ptr(text) }
                    .to_string_lossy()
                    .into_owned(),
            ),
        }
    }

    /// Waits for a state, and gives up when it goes past it or takes seconds.
    fn wait(&self, wanted: c_int, state: impl Fn(&Self) -> c_int) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            self.lock();
            let state = state(self);
            self.unlock();
            if state >= wanted {
                return state == wanted;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        false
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
                (pulse.pa_stream_set_read_callback)(self.stream, None, null_mut());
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
            if !self.heard.is_null() {
                drop(Box::from_raw(self.heard));
            }
        }
    }
}

/// Gives `take` back if there is no server.
pub(super) fn open(name: &str, take: Take) -> Result<Result<Box<dyn Device>, Refusal>, Take> {
    let name = CString::new(name).unwrap_or_default();
    let Some(mut this) = Pulse::get().and_then(|pulse| Connection::new(pulse, &name)) else {
        return Err(take);
    };
    Ok(match this.listen(&name, take) {
        Ok(()) => Ok(Box::new(this)),
        Err(why) => Err(why),
    })
}
