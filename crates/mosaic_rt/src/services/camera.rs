//! The camera, as `std/core/camera.mos` asks for it. [`mosaic_media`] has it, in programs that see something.

use crate::abi::{CameraSees, Image, Op, Shot, TextRef};
#[cfg(feature = "camera")]
use crate::core::borrow;
use crate::core::{give_bytes, give_new};
use crate::ops::{Answer, Arrival, Give, Ticket, arrive, done};
use crate::runtime::with;

/// The numbers of cases of `Seen` in the library.
#[cfg_attr(not(feature = "camera"), allow(dead_code))]
mod what {
    pub const OPENED: u8 = 0;
    pub const REFUSED: u8 = 1;
    pub const UNSUPPORTED: u8 = 2;
    pub const NOT_FOUND: u8 = 3;
    pub const BUSY: u8 = 4;
    pub const CLOSED: u8 = 5;
    pub const FAILED: u8 = 6;
    pub const SILENT: u8 = 7;
}

/// Whether one is open, how large its picture is, and which ones there are.
#[derive(Default)]
struct About {
    size: (u32, u32),
    is_front: bool,
    has_back: bool,
    has_front: bool,
}

/// Runs this for an operation on the thread of the program.
fn later(ticket: Ticket, give: impl FnOnce(*mut Op) + Send + 'static) {
    arrive(Arrival::Answer(ticket, Answer::Other(Give(Box::new(give)))));
}

/// On any thread.
fn say(ticket: Ticket, what: u8, about: About, text: String) {
    later(ticket, move |op| {
        let (width, height) = about.size;
        let state = CameraSees {
            what,
            width: width.into(),
            height: height.into(),
            is_front: about.is_front,
            has_back: about.has_back,
            has_front: about.has_front,
            text: give_new(&text),
        };
        done(op, state);
    });
}

/// On any thread. There is no photo if the data is empty.
fn give_photo(ticket: Ticket, data: Vec<u8>, (width, height): (u32, u32)) {
    later(ticket, move |op| {
        let shot = Shot {
            data: give_bytes(&data),
            width: width.into(),
            height: height.into(),
            text: give_new(""),
        };
        done(op, shot);
    });
}

#[cfg(feature = "camera")]
mod device {
    use std::sync::{Mutex, PoisonError};

    use mosaic_media::{Blind, Camera, Lens, Seen, Sight, View};

    use super::{About, give_photo, say, what};
    use crate::images::Film;
    use crate::ops::Ticket;
    use crate::runtime::with;

    static CAMERA: Mutex<Option<Camera>> = Mutex::new(None);

    /// What it sees, for views.
    pub static FILM: Film = Film {
        see: |_, is_seen| camera(|camera| camera.show(is_seen)),
        next: |_, spare| camera(|camera| camera.frame(spare)),
        #[cfg(feature = "headless")]
        is_late: |_, was_one| !was_one,
    };

    /// Does something with the camera. Nothing of the program runs meanwhile.
    pub fn camera<R>(f: impl FnOnce(&mut Camera) -> R) -> R {
        let mut camera = CAMERA.lock().unwrap_or_else(PoisonError::into_inner);
        f(camera.get_or_insert_with(|| {
            #[cfg(not(target_family = "wasm"))]
            {
                crate::ops::at_end(close);
                crate::stop::at_stop(hush);
            }
            #[cfg(target_os = "android")]
            mosaic_media::ask_for_camera_with(ask, crate::services::android::turned);
            Camera::new(tell, || crate::images::frame_is_there(0, &FILM))
        }))
    }

    /// The device is closed when the program ends.
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    fn close() {
        let camera = CAMERA.lock().unwrap_or_else(PoisonError::into_inner).take();
        drop(camera);
    }

    /// The same for a program that has stopped, perhaps in the middle of a call.
    #[cfg(not(target_family = "wasm"))]
    fn hush() {
        let camera = CAMERA.try_lock().ok().and_then(|mut camera| camera.take());
        drop(camera);
    }

    /// Why the program wants to see something, in its own words.
    #[cfg(target_os = "android")]
    static REASON: Mutex<String> = Mutex::new(String::new());

    /// Asks the person. It runs on a thread that may wait.
    #[cfg(target_os = "android")]
    fn ask() -> bool {
        let reason = (REASON.lock().unwrap_or_else(PoisonError::into_inner)).clone();
        crate::services::android::ask_to_see(&reason)
    }

    /// Notes the reason. Only Android leaves it to the program to show it.
    pub fn give_reason(reason: &str) {
        #[cfg(target_os = "android")]
        reason.clone_into(&mut REASON.lock().unwrap_or_else(PoisonError::into_inner));
        #[cfg(not(target_os = "android"))]
        let _ = reason;
    }

    /// Where the pictures come from, or nothing where the program gets gray ones: in tests, and if nobody sees it.
    pub fn lens() -> Option<Lens> {
        if with(|rt| rt.fake.is_none()) {
            return Some(Lens::System);
        }
        // `MOSAIC_CAMERA`: a program without a window sees something that moves, in this size, such as `640x480`.
        #[cfg(feature = "headless")]
        if let Some(size) = crate::front::var("MOSAIC_CAMERA") {
            let (width, height) = size.split_once('x').unwrap_or_default();
            return Some(match (width.parse(), height.parse()) {
                (Ok(width), Ok(height)) => Lens::Pattern(width, height),
                _ => Lens::Nothing(Blind::NotFound),
            });
        }
        None
    }

    /// On any thread.
    fn tell(ticket: Ticket, seen: Seen) {
        let sight = match seen {
            Seen::Shot(shot) => {
                let (data, size) =
                    shot.map_or_else(Default::default, |shot| (shot.data, shot.size));
                return give_photo(ticket, data, size);
            }
            Seen::Sight(sight) => sight,
        };
        let (what, text) = match sight {
            Sight::Opened(view) => {
                let View {
                    size,
                    is_front,
                    has_back,
                    has_front,
                } = view;
                let about = About {
                    size,
                    is_front,
                    has_back,
                    has_front,
                };
                return say(ticket, what::OPENED, about, String::new());
            }
            Sight::Closed => (what::CLOSED, String::new()),
            Sight::Failed(Blind::Refused) => (what::REFUSED, String::new()),
            Sight::Failed(Blind::Unsupported) => (what::UNSUPPORTED, String::new()),
            Sight::Failed(Blind::NotFound) => (what::NOT_FOUND, String::new()),
            Sight::Failed(Blind::Busy) => (what::BUSY, String::new()),
            Sight::Failed(Blind::Failed(why)) => (what::FAILED, why),
        };
        say(ticket, what, About::default(), text);
    }
}

/// `camera.start`
///
/// # Safety
/// `reason` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_camera_start(number: i32, front: bool, reason: TextRef) {
    #[cfg(feature = "camera")]
    if let Some(lens) = device::lens() {
        // SAFETY: the caller promises it.
        device::give_reason(unsafe { borrow(reason) });
        device::camera(|camera| camera.start(number, lens, front));
    }
    let _ = (number, front, reason);
}

/// `camera.stop`
#[unsafe(no_mangle)]
pub extern "C" fn mos_camera_stop(number: i32) {
    #[cfg(feature = "camera")]
    if device::lens().is_some() {
        device::camera(|camera| camera.stop(number));
    }
    let _ = number;
}

/// `camera.news`
#[unsafe(no_mangle)]
pub extern "C" fn mos_camera_news(op: *mut Op, number: i32) {
    let ticket = with(|rt| rt.ops.add_listening(op));
    #[cfg(feature = "camera")]
    if device::lens().is_some() {
        return device::camera(|camera| camera.news(number, ticket));
    }
    let _ = number;
    // In a test the program knows what to do.
    let is_seen = with(|rt| rt.fake.is_none());
    let what = if is_seen {
        what::UNSUPPORTED
    } else {
        what::SILENT
    };
    say(ticket, what, About::default(), String::new());
}

/// `camera.shoot`
#[unsafe(no_mangle)]
pub extern "C" fn mos_camera_shoot(op: *mut Op, number: i32) {
    let ticket = with(|rt| rt.ops.add(op));
    #[cfg(feature = "camera")]
    if device::lens().is_some() {
        return device::camera(|camera| camera.shoot(number, ticket));
    }
    let _ = number;
    give_photo(ticket, Vec::new(), (0, 0));
}

/// `camera.sight`: what it sees now, and whatever it sees later.
#[unsafe(no_mangle)]
pub extern "C" fn mos_camera_sight() -> *mut Image {
    #[cfg(feature = "camera")]
    return crate::images::live(0, &device::FILM);
    #[cfg(not(feature = "camera"))]
    crate::images::mos_image_still(0.0, 0.0)
}
