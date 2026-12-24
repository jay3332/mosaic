//! AAudio, which is there from Android 8 on. Before that, nothing is heard.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::mem::MaybeUninit;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{Device, Fill, Moment};
use crate::play::Frame;

const RTLD_NOW: c_int = 2;

unsafe extern "C" {
    fn dlopen(file: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

type Setter = unsafe extern "C" fn(*mut c_void, i32);
type Getter = unsafe extern "C" fn(*mut c_void) -> i32;
type Counter = unsafe extern "C" fn(*mut c_void) -> i64;
type Data = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, i32) -> i32;
type Failed = unsafe extern "C" fn(*mut c_void, *mut c_void, i32);

/// The functions of the library, in the order of [`NAMES`].
#[repr(C)]
struct AAudio {
    create_builder: unsafe extern "C" fn(*mut *mut c_void) -> i32,
    set_performance: Setter,
    set_format: Setter,
    set_channels: Setter,
    set_data: unsafe extern "C" fn(*mut c_void, Data, *mut c_void),
    set_error: unsafe extern "C" fn(*mut c_void, Failed, *mut c_void),
    open: unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32,
    delete_builder: Getter,
    start: Getter,
    stop: Getter,
    close: Getter,
    rate: Getter,
    burst: Getter,
    set_buffer: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    written: Counter,
    timestamp: unsafe extern "C" fn(*mut c_void, c_int, *mut i64, *mut i64) -> i32,
    state: Getter,
}

const NAMES: [&CStr; 17] = [
    c"AAudio_createStreamBuilder",
    c"AAudioStreamBuilder_setPerformanceMode",
    c"AAudioStreamBuilder_setFormat",
    c"AAudioStreamBuilder_setChannelCount",
    c"AAudioStreamBuilder_setDataCallback",
    c"AAudioStreamBuilder_setErrorCallback",
    c"AAudioStreamBuilder_openStream",
    c"AAudioStreamBuilder_delete",
    c"AAudioStream_requestStart",
    c"AAudioStream_requestStop",
    c"AAudioStream_close",
    c"AAudioStream_getSampleRate",
    c"AAudioStream_getFramesPerBurst",
    c"AAudioStream_setBufferSizeInFrames",
    c"AAudioStream_getFramesWritten",
    c"AAudioStream_getTimestamp",
    c"AAudioStream_getState",
];

const _: () = assert!(size_of::<AAudio>() == NAMES.len() * size_of::<*mut c_void>());

fn library() -> Option<&'static AAudio> {
    static LIBRARY: OnceLock<Option<AAudio>> = OnceLock::new();
    let load = || {
        // SAFETY: the name is a C string. The library belongs to the system and stays loaded.
        let library = unsafe { dlopen(c"libaaudio.so".as_ptr(), RTLD_NOW) };
        if library.is_null() {
            return None;
        }
        let mut table = MaybeUninit::<AAudio>::uninit();
        for (i, name) in NAMES.iter().enumerate() {
            // SAFETY: the library is open, the name is a C string, and the table has room for all of them, as checked above.
            unsafe {
                let function = dlsym(library, name.as_ptr());
                if function.is_null() {
                    return None;
                }
                table
                    .as_mut_ptr()
                    .cast::<*mut c_void>()
                    .add(i)
                    .write(function);
            }
        }
        // SAFETY: every pointer is written, none is null, and the types follow the header.
        Some(unsafe { table.assume_init() })
    };
    LIBRARY.get_or_init(load).as_ref()
}

/// The device saves its battery: 40 ms more until something is heard, and music needs no less.
const POWER_SAVING: i32 = 11;
const FLOAT: i32 = 2;
const CLOCK_MONOTONIC: c_int = 1;
const CONTINUE: i32 = 0;
/// The numbers of the states from "stopping" on.
const STOPPING: i32 = 9;

/// What the threads of the library need.
struct Asked {
    aaudio: &'static AAudio,
    fill: Fill,
    rate: u32,
    is_lost: AtomicBool,
}

unsafe extern "C" {
    fn clock_gettime(clock: c_int, time: *mut [std::ffi::c_long; 2]) -> c_int;
}

/// How many frames are written and not heard yet.
///
/// # Safety
/// The stream must live.
unsafe fn latency(aaudio: &AAudio, stream: *mut c_void, rate: u32) -> u32 {
    let (mut frame, mut at, mut now) = (0, 0, [0, 0]);
    // SAFETY: the pointers are valid.
    unsafe {
        let is_known = (aaudio.timestamp)(stream, CLOCK_MONOTONIC, &mut frame, &mut at) == 0
            && clock_gettime(CLOCK_MONOTONIC, &mut now) == 0;
        if !is_known {
            return 0;
        }
        // They have 32 bits on some phones.
        #[allow(clippy::useless_conversion)]
        let now = i64::from(now[0]) * 1_000_000_000 + i64::from(now[1]);
        let heard = frame + (now - at).clamp(0, 1_000_000_000) * i64::from(rate) / 1_000_000_000;
        ((aaudio.written)(stream) - heard).clamp(0, i64::from(rate) * 2) as u32
    }
}

unsafe extern "C" fn data(
    stream: *mut c_void,
    asked: *mut c_void,
    place: *mut c_void,
    count: i32,
) -> i32 {
    // SAFETY: this was given with the function, and lives until the stream is closed. Of these fields, only this thread changes
    // any. The memory has room for so many frames, and nobody else uses it now.
    unsafe {
        let (aaudio, rate) = (
            (*asked.cast::<Asked>()).aaudio,
            (*asked.cast::<Asked>()).rate,
        );
        let fill = &mut (*asked.cast::<Asked>()).fill;
        let count = usize::try_from(count).unwrap_or(0);
        place.cast::<Frame>().write_bytes(0, count);
        let frames = std::slice::from_raw_parts_mut(place.cast::<Frame>(), count);
        let moment = Moment {
            rate,
            latency: latency(aaudio, stream, rate),
            can_wait: false,
        };
        fill(frames, moment);
    }
    CONTINUE
}

/// The device is gone, such as headphones that were pulled out. The stream must not be closed from here.
unsafe extern "C" fn failed(_: *mut c_void, asked: *mut c_void, _: i32) {
    // SAFETY: this was given with the function, and lives until the stream is closed. The field may be used by several threads.
    unsafe { &(*asked.cast::<Asked>()).is_lost }.store(true, Ordering::Relaxed);
}

struct Stream {
    aaudio: &'static AAudio,
    stream: *mut c_void,
    asked: *mut Asked,
}

// SAFETY: the functions for a stream may be called from any thread, one at a time, and only one has it.
unsafe impl Send for Stream {}

impl Stream {
    fn open(aaudio: &'static AAudio, fill: impl FnOnce() -> Fill) -> Option<Self> {
        let mut this = Self {
            aaudio,
            stream: null_mut(),
            asked: Box::into_raw(Box::new(Asked {
                aaudio,
                fill: fill(),
                rate: 48000,
                is_lost: AtomicBool::new(false),
            })),
        };
        let mut builder = null_mut();
        // SAFETY: the pointers are valid, and what is given to the functions lives longer than the stream. The rate is set
        // before the stream starts to ask.
        let is_open = unsafe {
            (aaudio.create_builder)(&mut builder) == 0 && !builder.is_null() && {
                (aaudio.set_performance)(builder, POWER_SAVING);
                (aaudio.set_format)(builder, FLOAT);
                (aaudio.set_channels)(builder, 2);
                (aaudio.set_data)(builder, data, this.asked.cast());
                (aaudio.set_error)(builder, failed, this.asked.cast());
                let result = (aaudio.open)(builder, &mut this.stream);
                (aaudio.delete_builder)(builder);
                result == 0 && !this.stream.is_null()
            }
        };
        if !is_open {
            return None;
        }
        // SAFETY: the stream lives and doesn't run yet.
        let is_started = unsafe {
            (*this.asked).rate = u32::try_from((aaudio.rate)(this.stream)).unwrap_or(48000);
            (aaudio.start)(this.stream) == 0
        };
        is_started.then_some(this)
    }
}

impl Device for Stream {
    fn rate(&self) -> u32 {
        // SAFETY: it lives as long as the stream, and nobody changes this field any more.
        unsafe { (*self.asked).rate }
    }

    fn is_lost(&self) -> bool {
        // SAFETY: the field may be used by several threads, and the stream lives.
        unsafe {
            (*self.asked).is_lost.load(Ordering::Relaxed)
                || (self.aaudio.state)(self.stream) >= STOPPING
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: after closing, no function is called any more, and only then what they use goes.
        unsafe {
            if !self.stream.is_null() {
                (self.aaudio.stop)(self.stream);
                (self.aaudio.close)(self.stream);
            }
            drop(Box::from_raw(self.asked));
        }
    }
}

pub(super) fn open(fill: impl FnOnce() -> Fill) -> Option<Box<dyn Device>> {
    Some(Box::new(Stream::open(library()?, fill)?))
}
