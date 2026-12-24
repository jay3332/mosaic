//! Text on the clipboard.

use std::time::Duration;

use windows_sys::Win32::Foundation::{GlobalFree, HWND};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

use super::{from_wide, wide};

/// The clipboard while it is ours.
struct Open;

impl Open {
    fn new(owner: HWND) -> Option<Self> {
        // Another program may have it open for a moment.
        for _ in 0..10 {
            // SAFETY: the window is ours.
            if unsafe { OpenClipboard(owner) } != 0 {
                return Some(Self);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: it is open.
        unsafe { CloseClipboard() };
    }
}

pub(super) fn read(owner: HWND) -> Option<String> {
    let _open = Open::new(owner)?;
    // SAFETY: the clipboard is open, and keeps the memory until it is closed. Its size is known, so a missing zero does no harm.
    unsafe {
        let memory = GetClipboardData(u32::from(CF_UNICODETEXT));
        if memory.is_null() {
            return None;
        }
        let text = GlobalLock(memory).cast::<u16>();
        if text.is_null() {
            return None;
        }
        let result = from_wide(std::slice::from_raw_parts(text, GlobalSize(memory) / 2));
        GlobalUnlock(memory);
        Some(result.replace("\r\n", "\n"))
    }
}

pub(super) fn write(owner: HWND, text: &str) {
    // Other programs expect both characters at the end of a line.
    let text = wide(&text.replace("\r\n", "\n").replace('\n', "\r\n"));
    let Some(_open) = Open::new(owner) else {
        return;
    };
    // SAFETY: the clipboard is open. The memory is as large as the text, and belongs to the system when it accepts it.
    unsafe {
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2);
        let to = GlobalLock(memory).cast::<u16>();
        if to.is_null() {
            return;
        }
        to.copy_from_nonoverlapping(text.as_ptr(), text.len());
        GlobalUnlock(memory);
        if SetClipboardData(u32::from(CF_UNICODETEXT), memory).is_null() {
            GlobalFree(memory);
        }
    }
}
