//! Sleep, and the end of the session: a window that nobody sees hears of them. It is only there for programs that ask for it.

use std::cell::Cell;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Power::RegisterSuspendResumeNotification;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{create_hidden, state};
use crate::event::Notice;
use crate::reactor::{self, Item};

thread_local! {
    /// The program has heard of sleep, and not yet that it is over.
    static ASLEEP: Cell<bool> = const { Cell::new(false) };
    static WATCHING: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn watch() {
    if WATCHING.replace(true) {
        return;
    }
    // Not one that is only for messages: those don't hear what the system says to all windows. It ends with the thread, as the program does.
    if let Ok(window) = create_hidden("MosaicSession", procedure, null_mut()) {
        // SAFETY: our window. Computers that sleep with a part of them awake only tell windows that ask for it.
        unsafe { RegisterSuspendResumeNotification(window.cast(), DEVICE_NOTIFY_WINDOW_HANDLE) };
    }
}

fn tell(notice: Notice) {
    reactor::post(Item::Notice(notice));
}

/// # Safety
/// Only for the system to call.
unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        // The system waits about two seconds until this returns.
        WM_POWERBROADCAST => {
            match w as u32 {
                PBT_APMSUSPEND if !ASLEEP.replace(true) => tell(Notice::Sleep),
                // The second one comes only when there is a user.
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND if ASLEEP.replace(false) => {
                    tell(Notice::Wake);
                }
                _ => {}
            }
            1
        }
        // It may still be called off.
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            // Some installers end programs this way, and wait for their end.
            if w != 0
                && let Some(state) = state()
                && !state.quit.replace(true)
            {
                tell(Notice::Ending);
                state.wake.post();
            }
            0
        }
        // SAFETY: the arguments are the system's own.
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}
