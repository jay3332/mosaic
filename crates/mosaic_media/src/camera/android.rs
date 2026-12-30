//! The camera of a phone, through the part of Camera2 that is there without Java from Android 7 on. The person has to allow it before.

use std::ffi::{CStr, c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

use super::{Blind, Eye, View};
use crate::dl::library;
use crate::picture::android::Reader;
use crate::picture::convert::Colors;

type Object = *mut c_void;

library! {
    Cameras c"libcamera2ndk.so" {
        fn ACameraManager_create() -> Object;
        fn ACameraManager_delete(Object);
        fn ACameraManager_getCameraIdList(Object, *mut *mut Names) -> i32;
        fn ACameraManager_deleteCameraIdList(*mut Names);
        fn ACameraManager_getCameraCharacteristics(Object, *const c_char, *mut Object) -> i32;
        fn ACameraManager_openCamera(Object, *const c_char, *mut OfDevice, *mut Object) -> i32;
        fn ACameraMetadata_getConstEntry(Object, u32, *mut Entry) -> i32;
        fn ACameraMetadata_free(Object);
        fn ACameraDevice_close(Object) -> i32;
        fn ACameraDevice_createCaptureRequest(Object, i32, *mut Object) -> i32;
        fn ACameraDevice_createCaptureSession(Object, Object, *const OfSession, *mut Object) -> i32;
        fn ACaptureSessionOutputContainer_create(*mut Object) -> i32;
        fn ACaptureSessionOutputContainer_add(Object, Object) -> i32;
        fn ACaptureSessionOutputContainer_free(Object);
        fn ACaptureSessionOutput_create(Object, *mut Object) -> i32;
        fn ACaptureSessionOutput_free(Object);
        fn ACameraOutputTarget_create(Object, *mut Object) -> i32;
        fn ACameraOutputTarget_free(Object);
        fn ACaptureRequest_addTarget(Object, Object) -> i32;
        fn ACaptureRequest_free(Object);
        fn ACameraCaptureSession_setRepeatingRequest(Object, *mut c_void, i32, *mut Object, *mut i32) -> i32;
        fn ACameraCaptureSession_close(Object);
    }
}

/// `ACameraIdList`
#[repr(C)]
struct Names {
    count: i32,
    names: *const *const c_char,
}

/// `ACameraMetadata_const_entry`
#[repr(C)]
struct Entry {
    tag: u32,
    kind: u8,
    count: u32,
    data: *const c_void,
}

/// `ACameraDevice_StateCallbacks`
#[repr(C)]
struct OfDevice {
    with: *mut c_void,
    lost: unsafe extern "C" fn(*mut c_void, Object),
    failed: unsafe extern "C" fn(*mut c_void, Object, i32),
}

/// `ACameraCaptureSession_stateCallbacks`
#[repr(C)]
struct OfSession {
    with: *mut c_void,
    closed: unsafe extern "C" fn(*mut c_void, Object),
    ready: unsafe extern "C" fn(*mut c_void, Object),
    active: unsafe extern "C" fn(*mut c_void, Object),
}

const FACING: u32 = 8 << 16 | 5;
const FORMS: u32 = 13 << 16 | 10;
const ORIENTATION: u32 = 14 << 16 | 14;
/// Of [`FACING`]: it looks away from the person.
const BACK: u8 = 1;
/// Of [`FORMS`]: brightness and color apart.
const YUV: i32 = 0x23;
/// A request for pictures to look at.
const PREVIEW: i32 = 1;

const IN_USE: i32 = -10010;
const TOO_MANY: i32 = -10011;
const DISABLED: i32 = -10012;
const NOT_ALLOWED: i32 = -10013;

fn blind(problem: i32) -> Blind {
    match problem {
        IN_USE | TOO_MANY => Blind::Busy,
        DISABLED | NOT_ALLOWED => Blind::Refused,
        _ => Blind::Failed(format!("error {problem}")),
    }
}

/// What only the activity can say.
struct Activity {
    /// Asks the person whether the program may see, and waits for the answer.
    ask: fn() -> bool,
    /// By how many quarters the screen is turned.
    turned: fn() -> u8,
}

static ACTIVITY: OnceLock<Activity> = OnceLock::new();

/// See [`super::ask_for_camera_with`].
pub(super) fn ask_with(ask: fn() -> bool, turned: fn() -> u8) {
    let _ = ACTIVITY.set(Activity { ask, turned });
}

/// Another program has it now, or it is gone.
unsafe extern "C" fn lost(problem: *mut c_void, _: Object) {
    // SAFETY: this was given with the function, and lives until the camera is closed.
    unsafe { &*problem.cast::<AtomicI32>() }.store(IN_USE, Ordering::Relaxed);
}

unsafe extern "C" fn failed(problem: *mut c_void, _: Object, why: i32) {
    let why = match why {
        1 => IN_USE,
        2 => TOO_MANY,
        3 => DISABLED,
        why => why,
    };
    // SAFETY: as above.
    unsafe { &*problem.cast::<AtomicI32>() }.store(why, Ordering::Relaxed);
}

unsafe extern "C" fn nothing(_: *mut c_void, _: Object) {}

/// What is known of a camera.
struct Found {
    name: std::ffi::CString,
    is_back: bool,
    /// By how many quarters its pictures have to be turned to the right if the screen isn't turned.
    quarters: u8,
    size: (i32, i32),
}

struct Manager {
    cameras: &'static Cameras,
    manager: Object,
}

impl Drop for Manager {
    fn drop(&mut self) {
        // SAFETY: it isn't used any more.
        unsafe { (self.cameras.ACameraManager_delete)(self.manager) };
    }
}

impl Manager {
    fn all(&self) -> Result<Vec<Found>, i32> {
        let cameras = self.cameras;
        let mut names = null_mut();
        // SAFETY: the pointers are valid, there are so many names, and the list is given back after its last use.
        unsafe {
            let result = (cameras.ACameraManager_getCameraIdList)(self.manager, &mut names);
            if result != 0 || names.is_null() {
                return Err(result);
            }
            let count = usize::try_from((*names).count).unwrap_or(0);
            let all = (0..count)
                .filter_map(|at| self.about(CStr::from_ptr(*(*names).names.add(at))))
                .collect();
            (cameras.ACameraManager_deleteCameraIdList)(names);
            Ok(all)
        }
    }

    fn about(&self, name: &CStr) -> Option<Found> {
        let cameras = self.cameras;
        let mut facts = null_mut();
        // SAFETY: the pointers are valid. An entry has so many values of the type that the documentation says, as long as the facts are there.
        unsafe {
            let get = cameras.ACameraManager_getCameraCharacteristics;
            if get(self.manager, name.as_ptr(), &mut facts) != 0 || facts.is_null() {
                return None;
            }
            let entry = |tag| {
                let mut entry = Entry {
                    tag: 0,
                    kind: 0,
                    count: 0,
                    data: null(),
                };
                let result = (cameras.ACameraMetadata_getConstEntry)(facts, tag, &mut entry);
                (result == 0 && entry.count > 0 && !entry.data.is_null()).then_some(entry)
            };
            let is_back = entry(FACING).is_some_and(|entry| *entry.data.cast::<u8>() == BACK);
            let degrees = entry(ORIENTATION).map_or(0, |entry| *entry.data.cast::<i32>());
            let forms = entry(FORMS).map_or(&[][..], |entry| {
                std::slice::from_raw_parts(entry.data.cast::<i32>(), entry.count as usize)
            });
            let size = best(forms);
            (cameras.ACameraMetadata_free)(facts);
            Some(Found {
                name: name.to_owned(),
                is_back,
                quarters: (degrees.rem_euclid(360) / 90) as u8,
                size: size?,
            })
        }
    }
}

/// The size that is nearest to the one that is wanted. Each form has four numbers: what it is, a width, a height, and 0 if the camera gives it.
fn best(forms: &[i32]) -> Option<(i32, i32)> {
    let sizes = forms
        .as_chunks::<4>()
        .0
        .iter()
        .filter_map(|form| match *form {
            [YUV, width, height, 0] => Some((width, height)),
            _ => None,
        });
    sizes.min_by_key(|(width, height)| width.abs_diff(1280) + height.abs_diff(720))
}

/// See [`super::watch`].
pub(super) fn watch(eye: &mut Eye, is_front: bool) -> Blind {
    let (Some(cameras), Some(activity)) = (Cameras::get(), ACTIVITY.get()) else {
        return Blind::Unsupported;
    };
    if !(activity.ask)() {
        return Blind::Refused;
    }
    // SAFETY: it is given back in `drop`.
    let manager = Manager {
        cameras,
        manager: unsafe { (cameras.ACameraManager_create)() },
    };
    let all = match manager.all() {
        Ok(all) => all,
        Err(why) => return blind(why),
    };
    eye.begins(View {
        has_back: all.iter().any(|one| one.is_back),
        has_front: all.iter().any(|one| !one.is_back),
        ..View::default()
    });
    let wished = all.iter().position(|one| one.is_back != is_front);
    let Some(found) = all.get(wished.unwrap_or(0)) else {
        return Blind::NotFound;
    };
    eye.view.is_front = !found.is_back;
    let session = match Session::open(&manager, found) {
        Ok(session) => session,
        Err(why) => return why,
    };
    let colors = Colors {
        is_full: true,
        ..Colors::usual(0)
    };
    // The screen is only asked now and then.
    for turn in 0_u32.. {
        if eye.is_over() {
            break;
        }
        let problem = session.problem.load(Ordering::Relaxed);
        if problem != 0 {
            // The system also takes the camera from a program that goes away, which then closes it itself.
            let end = Instant::now() + Duration::from_secs(1);
            while !eye.is_over() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(20));
            }
            return blind(problem);
        }
        let quarters = if turn % 16 == 0 {
            session.quarters(found, (activity.turned)())
        } else {
            session.last.load(Ordering::Relaxed) as u8
        };
        let has_seen = (session.reader).take(true, colors, &mut |planes| {
            eye.look(planes, quarters);
        });
        if !has_seen {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    Blind::NotFound
}

/// An open camera.
struct Session {
    cameras: &'static Cameras,
    device: Object,
    output: Object,
    outputs: Object,
    target: Object,
    request: Object,
    session: Object,
    /// What the threads of the system say: a number of [`blind`], or 0.
    problem: Box<AtomicI32>,
    /// By how many quarters pictures are turned.
    last: AtomicI32,
    /// It lives longer than the camera, which paints into it.
    reader: Reader,
    /// The system keeps both of them only as long as the camera is open.
    of_device: Box<OfDevice>,
    of_session: Box<OfSession>,
}

impl Session {
    fn open(manager: &Manager, found: &Found) -> Result<Self, Blind> {
        let cameras = manager.cameras;
        let (width, height) = found.size;
        let reader = Reader::new(width, height).ok_or(Blind::Unsupported)?;
        let window = reader.window().ok_or(Blind::Unsupported)?;
        let problem = Box::new(AtomicI32::new(0));
        let with = (&raw const *problem).cast_mut().cast();
        let mut this = Self {
            cameras,
            device: null_mut(),
            output: null_mut(),
            outputs: null_mut(),
            target: null_mut(),
            request: null_mut(),
            session: null_mut(),
            problem,
            last: AtomicI32::new(0),
            reader,
            of_device: Box::new(OfDevice { with, lost, failed }),
            of_session: Box::new(OfSession {
                with: null_mut(),
                closed: nothing,
                ready: nothing,
                active: nothing,
            }),
        };
        let check = |result| match result {
            0 => Ok(()),
            _ => Err(blind(result)),
        };
        // SAFETY: the pointers are valid, each object is there before it is used, and all of them go in `drop`.
        unsafe {
            check((cameras.ACameraManager_openCamera)(
                manager.manager,
                found.name.as_ptr(),
                &mut *this.of_device,
                &mut this.device,
            ))?;
            check((cameras.ACaptureSessionOutput_create)(
                window,
                &mut this.output,
            ))?;
            check((cameras.ACaptureSessionOutputContainer_create)(
                &mut this.outputs,
            ))?;
            check((cameras.ACaptureSessionOutputContainer_add)(
                this.outputs,
                this.output,
            ))?;
            check((cameras.ACameraDevice_createCaptureSession)(
                this.device,
                this.outputs,
                &*this.of_session,
                &mut this.session,
            ))?;
            check((cameras.ACameraDevice_createCaptureRequest)(
                this.device,
                PREVIEW,
                &mut this.request,
            ))?;
            check((cameras.ACameraOutputTarget_create)(
                window,
                &mut this.target,
            ))?;
            check((cameras.ACaptureRequest_addTarget)(
                this.request,
                this.target,
            ))?;
            check((cameras.ACameraCaptureSession_setRepeatingRequest)(
                this.session,
                null_mut(),
                1,
                &mut this.request,
                null_mut(),
            ))?;
        }
        Ok(this)
    }

    /// By how many quarters its pictures have to be turned to the right on a screen that is turned by so many.
    fn quarters(&self, found: &Found, turned: u8) -> u8 {
        let quarters = turn_of(found.is_back, found.quarters, turned);
        self.last.store(quarters.into(), Ordering::Relaxed);
        quarters
    }
}

/// See [`Session::quarters`]. The front camera sees the screen from the other side.
fn turn_of(is_back: bool, own: u8, screen: u8) -> u8 {
    let screen = screen % 4;
    (own + if is_back { 4 - screen } else { screen }) % 4
}

impl Drop for Session {
    fn drop(&mut self) {
        let cameras = self.cameras;
        // SAFETY: what is there was made in `open`, and nothing is used after it was given back. The camera goes before the pictures' place.
        unsafe {
            if !self.session.is_null() {
                (cameras.ACameraCaptureSession_close)(self.session);
            }
            if !self.device.is_null() {
                (cameras.ACameraDevice_close)(self.device);
            }
            if !self.request.is_null() {
                (cameras.ACaptureRequest_free)(self.request);
            }
            if !self.target.is_null() {
                (cameras.ACameraOutputTarget_free)(self.target);
            }
            if !self.outputs.is_null() {
                (cameras.ACaptureSessionOutputContainer_free)(self.outputs);
            }
            if !self.output.is_null() {
                (cameras.ACaptureSessionOutput_free)(self.output);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_that_it_gives() {
        let forms = [
            0x21, 1280, 720, 0, YUV, 1280, 720, 1, YUV, 1920, 1080, 0, YUV, 1280, 960, 0,
        ];
        assert_eq!(best(&forms), Some((1280, 960)));
        assert_eq!(best(&[]), None);
    }

    #[test]
    fn pictures_stand_upright() {
        // A phone in the hand, and on its side.
        assert_eq!((turn_of(true, 1, 0), turn_of(true, 1, 1)), (1, 0));
        assert_eq!((turn_of(false, 3, 0), turn_of(false, 3, 1)), (3, 0));
    }
}
