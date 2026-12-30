//! A queue of CoreAudio, which converts what the device gives, after the person has allowed it.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2::{class, msg_send};
use objc2_foundation::NSString;

use super::{Device, LOOK, RATE, Refusal, Take, Wanted};
use crate::apple::{Status, StreamDescription, code, unsaid};

type Queue = *mut c_void;

/// The beginning of a buffer of the system.
#[repr(C)]
struct QueueBuffer {
    room: u32,
    place: *mut c_void,
    size: u32,
}

type Heard =
    unsafe extern "C" fn(*mut c_void, Queue, *mut QueueBuffer, *const c_void, u32, *const c_void);

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioQueueNewInput(
        format: *const StreamDescription,
        heard: Heard,
        data: *mut c_void,
        run_loop: *const c_void,
        mode: *const c_void,
        flags: u32,
        queue: *mut Queue,
    ) -> Status;
    fn AudioQueueAllocateBuffer(queue: Queue, size: u32, buffer: *mut *mut QueueBuffer) -> Status;
    fn AudioQueueEnqueueBuffer(
        queue: Queue,
        buffer: *mut QueueBuffer,
        packets: u32,
        descriptions: *const c_void,
    ) -> Status;
    fn AudioQueueStart(queue: Queue, at: *const c_void) -> Status;
    fn AudioQueueStop(queue: Queue, at_once: u8) -> Status;
    fn AudioQueueDispose(queue: Queue, at_once: u8) -> Status;
    fn AudioQueueGetProperty(
        queue: Queue,
        property: u32,
        value: *mut c_void,
        size: *mut u32,
    ) -> Status;
}

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeAudio: &'static NSString;
}

const IS_RUNNING: u32 = code(b"aqrn");
/// How many buffers go round, each with 20 ms.
const BUFFERS: usize = 6;

/// Gives what a buffer has, and the buffer back.
unsafe extern "C" fn heard(
    take: *mut c_void,
    queue: Queue,
    buffer: *mut QueueBuffer,
    _: *const c_void,
    _: u32,
    _: *const c_void,
) {
    // SAFETY: this was given with the function, and lives until the queue is gone. Only this thread uses it. The buffer has so many bytes, which are
    // samples of four bytes each.
    unsafe {
        let take = &mut *take.cast::<Take>();
        let count = (*buffer).size as usize / size_of::<f32>();
        if count > 0 {
            take(std::slice::from_raw_parts(
                (*buffer).place.cast::<f32>(),
                count,
            ));
        }
        AudioQueueEnqueueBuffer(queue, buffer, 0, null());
    }
}

/// Asks the person if nobody has yet, and waits for the answer.
fn is_allowed(wanted: &Wanted) -> Result<(), Refusal> {
    const NOT_ASKED: isize = 0;
    const ALLOWED: isize = 3;
    const WAITS: u8 = 0;
    const YES: u8 = 1;
    const NO: u8 = 2;
    if let Some(missing) = unsaid("NSMicrophoneUsageDescription") {
        return Err(Refusal::Failed(missing));
    }
    // SAFETY: the framework is linked, and these are the documented types.
    let state: isize = unsafe {
        msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: AVMediaTypeAudio]
    };
    match state {
        ALLOWED => return Ok(()),
        NOT_ASKED => {}
        _ => return Err(Refusal::Refused),
    }
    let answer = Arc::new(AtomicU8::new(WAITS));
    let theirs = Arc::clone(&answer);
    let block = RcBlock::new(move |yes: Bool| {
        theirs.store(if yes.as_bool() { YES } else { NO }, Ordering::Relaxed);
    });
    // SAFETY: these are the documented types. The system keeps a copy of the block, and calls it once on any thread.
    unsafe {
        let _: () = msg_send![
            class!(AVCaptureDevice),
            requestAccessForMediaType: AVMediaTypeAudio,
            completionHandler: &*block
        ];
    }
    while !wanted.is_over() {
        match answer.load(Ordering::Relaxed) {
            YES => return Ok(()),
            NO => return Err(Refusal::Refused),
            _ => std::thread::sleep(LOOK),
        }
    }
    Err(Refusal::Refused)
}

struct Input {
    queue: Queue,
    take: *mut Take,
    since: Instant,
}

impl Input {
    fn open(take: Take) -> Result<Self, Refusal> {
        let check = |status: Status| match status {
            0 => Ok(()),
            _ => Err(Refusal::Failed(format!("error {status}"))),
        };
        let mut this = Self {
            queue: null_mut(),
            take: Box::into_raw(Box::new(take)),
            since: Instant::now(),
        };
        let format = StreamDescription::floats(RATE, 1);
        // SAFETY: the pointers are valid, and what is given with the function lives longer than the queue. Without a loop, a thread of the queue calls it.
        unsafe {
            check(AudioQueueNewInput(
                &format,
                heard,
                this.take.cast(),
                null(),
                null(),
                0,
                &mut this.queue,
            ))?;
            for _ in 0..BUFFERS {
                let mut buffer = null_mut();
                let size = RATE / 50 * size_of::<f32>() as u32;
                check(AudioQueueAllocateBuffer(this.queue, size, &mut buffer))?;
                check(AudioQueueEnqueueBuffer(this.queue, buffer, 0, null()))?;
            }
            check(AudioQueueStart(this.queue, null()))?;
        }
        Ok(this)
    }
}

impl Device for Input {
    fn is_lost(&self) -> bool {
        let (mut runs, mut size) = (1_u32, size_of::<u32>() as u32);
        let place = (&raw mut runs).cast();
        // SAFETY: the queue lives, and the pointers and the size are right.
        let status = unsafe { AudioQueueGetProperty(self.queue, IS_RUNNING, place, &mut size) };
        (status != 0 || runs == 0) && self.since.elapsed() > Duration::from_secs(1)
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        // SAFETY: the function isn't called any more once the queue is stopped and gone, and only then what it uses goes.
        unsafe {
            if !self.queue.is_null() {
                AudioQueueStop(self.queue, 1);
                AudioQueueDispose(self.queue, 1);
            }
            drop(Box::from_raw(self.take));
        }
        #[cfg(not(target_os = "macos"))]
        crate::control::apple::session::record(false);
    }
}

/// Whether there is a microphone. A Mac without one would record silence.
#[cfg(target_os = "macos")]
fn is_there() -> bool {
    #[repr(C)]
    struct Address {
        property: u32,
        scope: u32,
        element: u32,
    }
    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        fn AudioObjectGetPropertyData(
            object: u32,
            address: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
            data: *mut c_void,
        ) -> Status;
    }
    const SYSTEM: u32 = 1;
    let address = Address {
        property: code(b"dIn "),
        scope: code(b"glob"),
        element: 0,
    };
    let (mut device, mut size) = (0_u32, size_of::<u32>() as u32);
    let place = (&raw mut device).cast();
    // SAFETY: the pointers and the size are right.
    let status =
        unsafe { AudioObjectGetPropertyData(SYSTEM, &address, 0, null(), &mut size, place) };
    status == 0 && device != 0
}

#[cfg(not(target_os = "macos"))]
fn is_there() -> bool {
    crate::control::apple::session::record(true)
}

pub(super) fn open(take: Take, wanted: &Wanted) -> Result<Box<dyn Device>, Refusal> {
    is_allowed(wanted)?;
    if !is_there() {
        return Err(Refusal::NotFound);
    }
    Ok(Box::new(Input::open(take)?))
}
