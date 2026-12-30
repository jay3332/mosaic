//! AAudio, which is there from Android 8 on, after the person has allowed it.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{Device, RATE, Refusal, Take, Wanted};
use crate::dl::library;

type Data = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, i32) -> i32;
type Failed = unsafe extern "C" fn(*mut c_void, *mut c_void, i32);

library! {
    AAudio c"libaaudio.so" {
        fn AAudio_createStreamBuilder(*mut *mut c_void) -> i32;
        fn AAudioStreamBuilder_setDirection(*mut c_void, i32);
        fn AAudioStreamBuilder_setSampleRate(*mut c_void, i32);
        fn AAudioStreamBuilder_setFormat(*mut c_void, i32);
        fn AAudioStreamBuilder_setChannelCount(*mut c_void, i32);
        fn AAudioStreamBuilder_setDataCallback(*mut c_void, Data, *mut c_void);
        fn AAudioStreamBuilder_setErrorCallback(*mut c_void, Failed, *mut c_void);
        fn AAudioStreamBuilder_openStream(*mut c_void, *mut *mut c_void) -> i32;
        fn AAudioStreamBuilder_delete(*mut c_void) -> i32;
        fn AAudioStream_requestStart(*mut c_void) -> i32;
        fn AAudioStream_requestStop(*mut c_void) -> i32;
        fn AAudioStream_close(*mut c_void) -> i32;
        fn AAudioStream_getState(*mut c_void) -> i32;
    }
}

const INPUT: i32 = 1;
const FLOAT: i32 = 2;
const CONTINUE: i32 = 0;
/// The numbers of the states from "stopping" on.
const STOPPING: i32 = 9;

/// Asks the person whether the program may record, and waits for the answer. Only whoever has the activity can do that.
static ASK: OnceLock<fn() -> bool> = OnceLock::new();

/// See [`ASK`].
pub(super) fn ask_with(ask: fn() -> bool) {
    let _ = ASK.set(ask);
}

/// What the threads of the library need.
struct Heard {
    take: Take,
    is_lost: AtomicBool,
}

unsafe extern "C" fn data(
    _: *mut c_void,
    heard: *mut c_void,
    place: *mut c_void,
    count: i32,
) -> i32 {
    // SAFETY: this was given with the function, and lives until the stream is closed. Only this thread changes the field. There are so many samples.
    unsafe {
        let take = &mut (*heard.cast::<Heard>()).take;
        let count = usize::try_from(count).unwrap_or(0);
        take(std::slice::from_raw_parts(place.cast::<f32>(), count));
    }
    CONTINUE
}

/// The device is gone. The stream must not be closed from here.
unsafe extern "C" fn failed(_: *mut c_void, heard: *mut c_void, _: i32) {
    // SAFETY: this was given with the function, and lives until the stream is closed. The field may be used by several threads.
    unsafe { &(*heard.cast::<Heard>()).is_lost }.store(true, Ordering::Relaxed);
}

struct Stream {
    aaudio: &'static AAudio,
    stream: *mut c_void,
    heard: *mut Heard,
}

impl Stream {
    fn open(aaudio: &'static AAudio, take: Take) -> Result<Self, Refusal> {
        let mut this = Self {
            aaudio,
            stream: null_mut(),
            heard: Box::into_raw(Box::new(Heard {
                take,
                is_lost: AtomicBool::new(false),
            })),
        };
        let mut builder = null_mut();
        // SAFETY: the pointers are valid, and what is given to the functions lives longer than the stream.
        let result = unsafe {
            let result = (aaudio.AAudio_createStreamBuilder)(&mut builder);
            if result != 0 || builder.is_null() {
                return Err(Refusal::Unsupported);
            }
            (aaudio.AAudioStreamBuilder_setDirection)(builder, INPUT);
            (aaudio.AAudioStreamBuilder_setSampleRate)(builder, RATE as i32);
            (aaudio.AAudioStreamBuilder_setFormat)(builder, FLOAT);
            (aaudio.AAudioStreamBuilder_setChannelCount)(builder, 1);
            (aaudio.AAudioStreamBuilder_setDataCallback)(builder, data, this.heard.cast());
            (aaudio.AAudioStreamBuilder_setErrorCallback)(builder, failed, this.heard.cast());
            let mut result = (aaudio.AAudioStreamBuilder_openStream)(builder, &mut this.stream);
            (aaudio.AAudioStreamBuilder_delete)(builder);
            if result == 0 {
                result = (aaudio.AAudioStream_requestStart)(this.stream);
            }
            result
        };
        if result == 0 {
            Ok(this)
        } else {
            Err(Refusal::Failed(format!("error {result}")))
        }
    }
}

impl Device for Stream {
    fn is_lost(&self) -> bool {
        // SAFETY: the field may be used by several threads, and the stream lives.
        unsafe {
            (*self.heard).is_lost.load(Ordering::Relaxed)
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
            drop(Box::from_raw(self.heard));
        }
    }
}

pub(super) fn open(take: Take, _: &Wanted) -> Result<Box<dyn Device>, Refusal> {
    let aaudio = AAudio::get().ok_or(Refusal::Unsupported)?;
    if !ASK.get().is_none_or(|ask| ask()) {
        return Err(Refusal::Refused);
    }
    Ok(Box::new(Stream::open(aaudio, take)?))
}
