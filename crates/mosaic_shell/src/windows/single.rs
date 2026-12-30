//! A program that is there only once: the first one has a mutex and a hidden window with its id, and the next one hands over what it was started for as
//! `WM_COPYDATA`.
//!
//! The mutex is only open to the same user, and the next one looks whose window it is. The first one can't be sure who has sent something: so what comes is
//! worth no more trust than the arguments of `main`, which anybody can have the system give to the program.

use std::cell::Cell;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows_sys::Win32::Security::{
    EqualSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{create_hidden, state, wide};
use crate::event::Notice;
use crate::options::{Options, fits_once};
use crate::reactor::{self, Item};

const CLASS: &str = "MosaicOnce";
/// Says that the data are addresses with zeros between them: `MOS1`.
const ADDRESSES: usize = 0x4d4f_5331;
/// How long the program that runs may take. After that, there are two of them, which is better than none.
const LATE: Duration = Duration::from_secs(2);

thread_local! {
    /// The mutex and the window of this program.
    static OURS: Cell<(HANDLE, HWND)> = const { Cell::new((null_mut(), null_mut())) };
}

/// Whether a program with this id runs already and has what this one was started for.
pub(super) fn is_elsewhere(options: &Options) -> bool {
    let Some(addresses) = options.once.as_ref().filter(|_| !options.id.is_empty()) else {
        return false;
    };
    let name = wide(&format!("Local\\MosaicOnce.{}", options.id));
    let until = Instant::now() + LATE;
    loop {
        // SAFETY: a string that ends with zero.
        let mutex = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        // SAFETY: always works. Nothing was called in between.
        if mutex.is_null() || unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            OURS.set((mutex, null_mut()));
            return false;
        }
        // SAFETY: ours. Otherwise the next one would believe that it isn't the first.
        unsafe { CloseHandle(mutex) };
        // SAFETY: strings that end with zero.
        let window = unsafe {
            FindWindowExW(
                HWND_MESSAGE,
                null_mut(),
                wide(CLASS).as_ptr(),
                wide(&options.id).as_ptr(),
            )
        };
        if !window.is_null() {
            return hand_over(window, addresses);
        }
        // It has just begun, or is about to end.
        if Instant::now() > until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Lets others find this program.
pub(super) fn listen(options: &Options) {
    let (mutex, _) = OURS.get();
    if mutex.is_null() {
        return;
    }
    if let Ok(window) = create_hidden(CLASS, procedure, HWND_MESSAGE) {
        OURS.set((mutex, window));
        // SAFETY: our window, and a string that ends with zero.
        unsafe { SetWindowTextW(window, wide(&options.id).as_ptr()) };
    }
}

/// From now on, another start is the first one.
pub(super) fn end() {
    let (mutex, window) = OURS.replace((null_mut(), null_mut()));
    // SAFETY: both are ours, on their thread.
    unsafe {
        if !window.is_null() {
            DestroyWindow(window);
        }
        if !mutex.is_null() {
            CloseHandle(mutex);
        }
    }
}

/// Whether the program with this window has taken the addresses.
fn hand_over(window: HWND, addresses: &[String]) -> bool {
    let mut process = 0;
    // SAFETY: valid for writing. If the window is gone, it fails.
    unsafe { GetWindowThreadProcessId(window, &raw mut process) };
    if process == 0 || !fits_once(addresses) || !is_same_user(process) {
        return false;
    }
    let text = addresses.join("\0");
    let data = COPYDATASTRUCT {
        dwData: ADDRESSES,
        cbData: text.len() as u32,
        lpData: text.as_ptr().cast_mut().cast(),
    };
    let mut taken = 0;
    // SAFETY: the text is there until the call is over, and is only read. The other program may come to the front, as this one could.
    let sent = unsafe {
        AllowSetForegroundWindow(process);
        SendMessageTimeoutW(
            window,
            WM_COPYDATA,
            0,
            (&raw const data) as LPARAM,
            SMTO_ABORTIFHUNG,
            LATE.as_millis() as u32,
            &raw mut taken,
        )
    };
    sent != 0 && taken == 1
}

fn is_same_user(process: u32) -> bool {
    // SAFETY: the handles are closed, and nobody uses the users after their memory.
    unsafe {
        let other = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if other.is_null() {
            return false;
        }
        let users = (user_of(GetCurrentProcess()), user_of(other));
        CloseHandle(other);
        let (Some(own), Some(other)) = users else {
            return false;
        };
        let user = |of: &[u64]| (*of.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        EqualSid(user(&own), user(&other)) != 0
    }
}

/// A `TOKEN_USER` with what it points to. Numbers, so that it is at a place where it can be.
///
/// # Safety
/// `process` is an open process.
unsafe fn user_of(process: HANDLE) -> Option<Vec<u64>> {
    // SAFETY: the memory is as large as is said.
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &raw mut token) == 0 {
            return None;
        }
        let mut size = 0;
        GetTokenInformation(token, TokenUser, null_mut(), 0, &raw mut size);
        let mut user = vec![0u64; (size as usize).div_ceil(8)];
        let is_there = GetTokenInformation(
            token,
            TokenUser,
            user.as_mut_ptr().cast(),
            size,
            &raw mut size,
        );
        CloseHandle(token);
        (is_there != 0 && user.len() * 8 >= size_of::<TOKEN_USER>()).then_some(user)
    }
}

/// The addresses in a message, if it is one of ours.
fn addresses_in(data: &COPYDATASTRUCT) -> Option<Vec<String>> {
    if data.dwData != ADDRESSES {
        return None;
    }
    if data.cbData == 0 || data.lpData.is_null() {
        return Some(Vec::new());
    }
    // SAFETY: the system has copied as many bytes for this program.
    let bytes =
        unsafe { std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize) };
    let text = std::str::from_utf8(bytes).ok()?;
    let addresses: Vec<String> = text.split('\0').map(str::to_owned).collect();
    fits_once(&addresses).then_some(addresses)
}

/// # Safety
/// Only for the system to call.
unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message != WM_COPYDATA {
        // SAFETY: the arguments are the system's own.
        return unsafe { DefWindowProcW(window, message, w, l) };
    }
    // SAFETY: what the message carries.
    let Some(data) = (unsafe { (l as *const COPYDATASTRUCT).as_ref() }) else {
        return 0;
    };
    let (Some(addresses), Some(state)) = (addresses_in(data), state()) else {
        return 0;
    };
    // The program is about to end, so the other one starts.
    if state.quit.get() {
        return 0;
    }
    // Not at once: whoever has sent it waits for the answer.
    reactor::queue(Item::Notice(Notice::Open(addresses)));
    state.wake.post();
    1
}
