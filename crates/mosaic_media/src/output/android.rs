//! AAudio, which is there from Android 8 on. Before that, nothing is heard.

use std::ffi::{c_int, c_void};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{Device, Fill, Moment};
use crate::dl::library;
use crate::play::Frame;

type Data = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, i32) -> i32;
type Failed = unsafe extern "C" fn(*mut c_void, *mut c_void, i32);

library! {
    AAudio c"libaaudio.so" {
        fn AAudio_createStreamBuilder(*mut *mut c_void) -> i32;
        fn AAudioStreamBuilder_setPerformanceMode(*mut c_void, i32);
        fn AAudioStreamBuilder_setFormat(*mut c_void, i32);
        fn AAudioStreamBuilder_setChannelCount(*mut c_void, i32);
        fn AAudioStreamBuilder_setDataCallback(*mut c_void, Data, *mut c_void);
        fn AAudioStreamBuilder_setErrorCallback(*mut c_void, Failed, *mut c_void);
        fn AAudioStreamBuilder_openStream(*mut c_void, *mut *mut c_void) -> i32;
        fn AAudioStreamBuilder_delete(*mut c_void) -> i32;
        fn AAudioStream_requestStart(*mut c_void) -> i32;
        fn AAudioStream_requestStop(*mut c_void) -> i32;
        fn AAudioStream_close(*mut c_void) -> i32;
        fn AAudioStream_getSampleRate(*mut c_void) -> i32;
        fn AAudioStream_getFramesWritten(*mut c_void) -> i64;
        fn AAudioStream_getTimestamp(*mut c_void, c_int, *mut i64, *mut i64) -> i32;
        fn AAudioStream_getState(*mut c_void) -> i32;
    }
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
        let is_known =
            (aaudio.AAudioStream_getTimestamp)(stream, CLOCK_MONOTONIC, &mut frame, &mut at) == 0
                && clock_gettime(CLOCK_MONOTONIC, &mut now) == 0;
        if !is_known {
            return 0;
        }
        // They have 32 bits on some phones.
        #[allow(clippy::useless_conversion)]
        let now = i64::from(now[0]) * 1_000_000_000 + i64::from(now[1]);
        let heard = frame + (now - at).clamp(0, 1_000_000_000) * i64::from(rate) / 1_000_000_000;
        ((aaudio.AAudioStream_getFramesWritten)(stream) - heard).clamp(0, i64::from(rate) * 2)
            as u32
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
            (aaudio.AAudio_createStreamBuilder)(&mut builder) == 0 && !builder.is_null() && {
                (aaudio.AAudioStreamBuilder_setPerformanceMode)(builder, POWER_SAVING);
                (aaudio.AAudioStreamBuilder_setFormat)(builder, FLOAT);
                (aaudio.AAudioStreamBuilder_setChannelCount)(builder, 2);
                (aaudio.AAudioStreamBuilder_setDataCallback)(builder, data, this.asked.cast());
                (aaudio.AAudioStreamBuilder_setErrorCallback)(builder, failed, this.asked.cast());
                let result = (aaudio.AAudioStreamBuilder_openStream)(builder, &mut this.stream);
                (aaudio.AAudioStreamBuilder_delete)(builder);
                result == 0 && !this.stream.is_null()
            }
        };
        if !is_open {
            return None;
        }
        // SAFETY: the stream lives and doesn't run yet.
        let is_started = unsafe {
            (*this.asked).rate =
                u32::try_from((aaudio.AAudioStream_getSampleRate)(this.stream)).unwrap_or(48000);
            (aaudio.AAudioStream_requestStart)(this.stream) == 0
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
                || (self.aaudio.AAudioStream_getState)(self.stream) >= STOPPING
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: after closing, no function is called any more, and only then what they use goes.
        unsafe {
            if !self.stream.is_null() {
                (self.aaudio.AAudioStream_requestStop)(self.stream);
                (self.aaudio.AAudioStream_close)(self.stream);
            }
            drop(Box::from_raw(self.asked));
        }
    }
}

pub(super) fn open(fill: impl FnOnce() -> Fill) -> Option<Box<dyn Device>> {
    Some(Box::new(Stream::open(AAudio::get()?, fill)?))
}
