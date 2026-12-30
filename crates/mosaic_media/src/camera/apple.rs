//! `AVCaptureSession`, after the person has allowed it.

use std::ffi::{CStr, c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, Bool, NSObject};
use objc2::{ClassType, DeclaredClass, class, declare_class, msg_send, msg_send_id, mutability};
use objc2_foundation::NSString;

use super::{Blind, Eye, Shared, View};
use crate::apple::unsaid;
use crate::picture::apple::{Sample, kind, look, settings};

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVCaptureSessionPreset1280x720: &'static NSString;
}

unsafe extern "C" {
    fn dispatch_queue_create(name: *const c_char, kind: *const c_void) -> *mut AnyObject;
    fn dispatch_release(queue: *mut AnyObject);
    fn dispatch_sync_f(queue: *mut AnyObject, with: *mut c_void, run: extern "C" fn(*mut c_void));
}

/// How often it looks whether anything has changed.
const LOOK: Duration = Duration::from_millis(50);
/// `AVCaptureDevicePositionBack`
const BACK: isize = 1;

/// Who gets the pictures, or null when nobody does any more.
struct Place(Mutex<*mut Eye>);

// SAFETY: the pointer is only used by whoever holds the lock, and an eye may be used from any thread.
unsafe impl Send for Place {}
// SAFETY: as above.
unsafe impl Sync for Place {}

declare_class!(
    /// Gets the pictures of a session, one after the other.
    struct Watcher;

    // SAFETY: all threads can use what it has, and nothing is done when it is freed.
    unsafe impl ClassType for Watcher {
        type Super = NSObject;
        type Mutability = mutability::Immutable;
        const NAME: &'static str = "MosaicWatcher";
    }

    impl DeclaredClass for Watcher {
        type Ivars = Arc<Place>;
    }

    // SAFETY: the types are those of `AVCaptureVideoDataOutputSampleBufferDelegate`.
    unsafe impl Watcher {
        #[method(captureOutput:didOutputSampleBuffer:fromConnection:)]
        fn seen(&self, _output: &AnyObject, sample: Sample, _connection: &AnyObject) {
            let eye = self.ivars().0.lock();
            let eye = eye.unwrap_or_else(PoisonError::into_inner);
            // SAFETY: the pointer is null, or valid as long as the lock is held. The sample lives as long as this call.
            unsafe {
                if let Some(eye) = eye.as_mut() {
                    look(sample, &mut |planes| eye.look(planes, 0));
                }
            }
        }
    }
);

/// Asks the person if nobody has yet, and waits for the answer.
fn is_allowed(shared: &Shared) -> bool {
    const NOT_ASKED: isize = 0;
    const ALLOWED: isize = 3;
    const WAITS: u8 = 0;
    const YES: u8 = 1;
    const NO: u8 = 2;
    // SAFETY: the framework is linked, and these are the documented types.
    let state: isize =
        unsafe { msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: kind()] };
    if state != NOT_ASKED {
        return state == ALLOWED;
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
            requestAccessForMediaType: kind(),
            completionHandler: &*block
        ];
    }
    while !shared.lock().is_over {
        match answer.load(Ordering::Relaxed) {
            WAITS => std::thread::sleep(LOOK),
            answer => return answer == YES,
        }
    }
    false
}

/// See [`super::watch`].
pub(super) fn watch(eye: &mut Eye, is_front: bool) -> Blind {
    let shared = Arc::clone(&eye.shared);
    if let Some(missing) = unsaid("NSCameraUsageDescription") {
        return Blind::Failed(missing);
    }
    if !is_allowed(&shared) {
        return Blind::Refused;
    }
    autoreleasepool(|_| {
        let Some((device, is_back)) = find(eye, is_front) else {
            return Blind::NotFound;
        };
        eye.view.is_front = !is_back;
        let place = Arc::new(Place(Mutex::new(eye)));
        let session = match Session::open(&device, &place) {
            Ok(session) => session,
            Err(why) => return why,
        };
        while !shared.lock().is_over {
            std::thread::sleep(LOOK);
            // SAFETY: the device lives.
            let is_there: Bool = unsafe { msg_send![&device, isConnected] };
            if !is_there.as_bool() {
                break;
            }
            #[cfg(target_os = "ios")]
            session.turn();
        }
        drop(session);
        Blind::NotFound
    })
}

/// The camera for this side, or another one, and whether it looks away from the person. It notes which ones there are.
fn find(eye: &mut Eye, is_front: bool) -> Option<(Retained<AnyObject>, bool)> {
    // SAFETY: these are the documented types.
    unsafe {
        let all: Retained<AnyObject> =
            msg_send_id![class!(AVCaptureDevice), devicesWithMediaType: kind()];
        let count: usize = msg_send![&all, count];
        let all = (0..count).map(|at| {
            let device: Retained<AnyObject> = msg_send_id![&all, objectAtIndex: at];
            let position: isize = msg_send![&device, position];
            (device, position == BACK)
        });
        let mut all: Vec<_> = all.collect();
        eye.begins(View {
            has_back: all.iter().any(|(_, is_back)| *is_back),
            has_front: all.iter().any(|(_, is_back)| !is_back),
            ..View::default()
        });
        // A computer knows which of several the person likes best.
        let usual: Option<Retained<AnyObject>> =
            msg_send_id![class!(AVCaptureDevice), defaultDeviceWithMediaType: kind()];
        if let Some(usual) = usual {
            let position: isize = msg_send![&usual, position];
            all.insert(0, (usual, position == BACK));
        }
        let wished = all.iter().position(|(_, is_back)| *is_back != is_front);
        (!all.is_empty()).then(|| all.swap_remove(wished.unwrap_or(0)))
    }
}

/// An open camera.
struct Session {
    session: Retained<AnyObject>,
    output: Retained<AnyObject>,
    /// The thread that the pictures come on.
    queue: *mut AnyObject,
    place: Arc<Place>,
    _watcher: Retained<Watcher>,
}

impl Session {
    fn open(device: &AnyObject, place: &Arc<Place>) -> Result<Self, Blind> {
        const NAME: &CStr = c"camera";
        // SAFETY: these are the documented types. The output doesn't keep the watcher, but the session here does.
        unsafe {
            let mut error: *mut AnyObject = null_mut();
            let input: Option<Retained<AnyObject>> = msg_send_id![
                class!(AVCaptureDeviceInput),
                deviceInputWithDevice: device,
                error: &mut error
            ];
            let Some(input) = input else {
                return Err(Blind::Failed(words(error)));
            };
            let watcher = Watcher::alloc().set_ivars(Arc::clone(place));
            let this = Self {
                session: msg_send_id![class!(AVCaptureSession), new],
                output: msg_send_id![class!(AVCaptureVideoDataOutput), new],
                queue: dispatch_queue_create(NAME.as_ptr(), null()),
                place: Arc::clone(place),
                _watcher: msg_send_id![super(watcher), init],
            };
            let (session, output) = (&this.session, &this.output);
            let size = AVCaptureSessionPreset1280x720;
            let can: Bool = msg_send![session, canSetSessionPreset: size];
            if can.as_bool() {
                let _: () = msg_send![session, setSessionPreset: size];
            }
            let can_read: Bool = msg_send![session, canAddInput: &*input];
            let can_write: Bool = msg_send![session, canAddOutput: &**output];
            if !can_read.as_bool() || !can_write.as_bool() {
                return Err(Blind::Unsupported);
            }
            let _: () = msg_send![session, addInput: &*input];
            let _: () = msg_send![output, setVideoSettings: &*settings()];
            let _: () = msg_send![output, setAlwaysDiscardsLateVideoFrames: Bool::YES];
            let _: () = msg_send![
                output,
                setSampleBufferDelegate: &*this._watcher,
                queue: this.queue
            ];
            let _: () = msg_send![session, addOutput: &**output];
            #[cfg(target_os = "ios")]
            this.turn();
            let _: () = msg_send![session, startRunning];
            Ok(this)
        }
    }

    /// Lets the pictures stand as the program does: the system turns them.
    #[cfg(target_os = "ios")]
    fn turn(&self) {
        let way = way::now();
        // SAFETY: these are the documented types, and the ways of a window have the same numbers.
        unsafe {
            let connection: Option<Retained<AnyObject>> =
                msg_send_id![&self.output, connectionWithMediaType: kind()];
            let Some(connection) = connection else {
                return;
            };
            let old: isize = msg_send![&connection, videoOrientation];
            if way != 0 && way != old {
                let _: () = msg_send![&connection, setVideoOrientation: way];
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        extern "C" fn nothing(_: *mut c_void) {}
        *(self.place.0.lock()).unwrap_or_else(PoisonError::into_inner) = null_mut();
        // SAFETY: the objects live, and the last call of the watcher is over when the queue has done nothing after it.
        unsafe {
            let none: *mut AnyObject = null_mut();
            let _: () = msg_send![&self.session, stopRunning];
            let _: () = msg_send![&self.output, setSampleBufferDelegate: none, queue: none];
            dispatch_sync_f(self.queue, null_mut(), nothing);
            dispatch_release(self.queue);
        }
    }
}

/// What an error says.
///
/// # Safety
/// It must be an `NSError`, or null.
unsafe fn words(error: *mut AnyObject) -> String {
    // SAFETY: the caller promises that.
    unsafe {
        let Some(error) = error.as_ref() else {
            return "the camera can't be opened".to_owned();
        };
        let text: Retained<NSString> = msg_send_id![error, localizedDescription];
        text.to_string()
    }
}

/// How the program stands, which only its main thread may ask.
#[cfg(target_os = "ios")]
mod way {
    use std::sync::atomic::AtomicIsize;

    use super::*;

    static WAY: AtomicIsize = AtomicIsize::new(0);

    /// `UIInterfaceOrientation` as it was a moment ago. 0 if it isn't known yet.
    pub fn now() -> isize {
        unsafe extern "C" {
            static _dispatch_main_q: c_void;
            fn dispatch_async_f(
                queue: *const c_void,
                with: *mut c_void,
                run: extern "C" fn(*mut c_void),
            );
        }
        // SAFETY: the main queue lives forever, and the function needs nothing.
        unsafe { dispatch_async_f(&raw const _dispatch_main_q, null_mut(), ask) };
        WAY.load(Ordering::Relaxed)
    }

    extern "C" fn ask(_: *mut c_void) {
        // SAFETY: these are the documented types, and this is the main thread.
        unsafe {
            let app: Retained<AnyObject> = msg_send_id![class!(UIApplication), sharedApplication];
            let scenes: Retained<AnyObject> = msg_send_id![&app, connectedScenes];
            let scene: Option<Retained<AnyObject>> = msg_send_id![&scenes, anyObject];
            let Some(scene) = scene else {
                return;
            };
            let is_window: Bool = msg_send![&scene, isKindOfClass: class!(UIWindowScene)];
            if is_window.as_bool() {
                let way: isize = msg_send![&scene, interfaceOrientation];
                WAY.store(way, Ordering::Relaxed);
            }
        }
    }
}
