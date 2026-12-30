//! An address of this computer for one answer of a browser, as `doorway` in `std/core/services.mos` asks for it. [`mosaic_socket::Door`] is it.

#[cfg(not(target_family = "wasm"))]
use std::sync::{Mutex, MutexGuard, PoisonError};

#[cfg(not(target_family = "wasm"))]
use mosaic_socket::Door;

use crate::abi::{Op, TextRef};
use crate::ops::Answer;

#[cfg(not(target_family = "wasm"))]
fn doors() -> MutexGuard<'static, Vec<Door>> {
    static DOORS: Mutex<Vec<Door>> = Mutex::new(Vec::new());
    DOORS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `doorway.open`: the port, or 0.
///
/// # Safety
/// All are strings of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_door_open(path: TextRef, language: TextRef, text: TextRef) -> i32 {
    #[cfg(target_family = "wasm")]
    {
        let _ = (path, language, text);
        0
    }
    #[cfg(not(target_family = "wasm"))]
    {
        use crate::core::borrow;

        if super::gamepad::is_alone() {
            return mosaic_socket::MADE_UP_PORT.into();
        }
        // SAFETY: the caller promises it.
        let (path, language, text) = unsafe { (borrow(path), borrow(language), borrow(text)) };
        let Some(door) = Door::open(path, language, text) else {
            return 0;
        };
        let port = door.port();
        doors().push(door);
        port.into()
    }
}

/// `doorway.hear`
#[unsafe(no_mangle)]
pub extern "C" fn mos_door_hear(op: *mut Op, port: i32) {
    #[cfg(not(target_family = "wasm"))]
    {
        if super::gamepad::is_alone() {
            // The operation isn't even noted, and never ends.
            return;
        }
        let of = |door: &&Door| i32::from(door.port()) == port;
        let ear = doors().iter().find(of).map(Door::ear);
        if let Some(ear) = ear {
            return crate::ops::start(op, "door", move |_| Answer::Text(ear.next()));
        }
    }
    let _ = port;
    crate::ops::answer_later(op, Answer::Text(None));
}

/// `doorway.close`
#[unsafe(no_mangle)]
pub extern "C" fn mos_door_close(port: i32) {
    #[cfg(not(target_family = "wasm"))]
    doors().retain(|door| i32::from(door.port()) != port);
    #[cfg(target_family = "wasm")]
    let _ = port;
}
