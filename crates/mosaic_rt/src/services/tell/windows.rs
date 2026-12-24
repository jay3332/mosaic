//! Messages on Windows, which come from an icon in the task bar that is there as long as the message is.

use std::ptr;
use std::sync::mpsc;
use std::time::Duration;

use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_TIP, NIIF_NOSOUND, NIIF_USER, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, HWND_MESSAGE, IDI_APPLICATION, LoadIconW,
    MSG, PM_REMOVE, PeekMessageW,
};

/// How long the icon stays.
const TIME: Duration = Duration::from_secs(10);

/// Copies a text into a field with room for so many units and a 0, without cutting a character in half.
fn fill<const N: usize>(field: &mut [u16; N], text: &str) {
    let mut at = 0;
    for c in text.chars() {
        if at + c.len_utf16() >= N {
            break;
        }
        at += c.encode_utf16(&mut field[at..]).len();
    }
    field[at] = 0;
}

pub(super) fn notify(app: &str, title: &str, text: &str) -> bool {
    let [app, title, text] = [app, title, text].map(str::to_owned);
    let (send, shown) = mpsc::channel();
    // The icon needs a window, and that a thread which stays with it.
    crate::ops::work("notification", move || {
        // SAFETY: the window belongs to this thread and is destroyed at the end. The class is one of the system.
        unsafe {
            let class: Vec<u16> = "Static\0".encode_utf16().collect();
            let window = CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            let mut data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: window,
                uID: 1,
                uFlags: NIF_ICON | NIF_INFO | NIF_TIP,
                hIcon: LoadIconW(ptr::null_mut(), IDI_APPLICATION),
                dwInfoFlags: NIIF_USER | NIIF_NOSOUND,
                ..std::mem::zeroed()
            };
            fill(&mut data.szTip, &app);
            fill(&mut data.szInfoTitle, &title);
            // Without a text there would be no message.
            fill(&mut data.szInfo, if text.is_empty() { " " } else { &text });
            let is_shown = !window.is_null() && Shell_NotifyIconW(NIM_ADD, &raw const data) != 0;
            // Nobody waits any more if the program is ending.
            let _ = send.send(is_shown);
            if is_shown {
                let end = std::time::Instant::now() + TIME;
                let mut message: MSG = std::mem::zeroed();
                while std::time::Instant::now() < end {
                    while PeekMessageW(&raw mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        DispatchMessageW(&raw const message);
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Shell_NotifyIconW(NIM_DELETE, &raw const data);
            }
            DestroyWindow(window);
        }
    });
    shown.recv().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_are_cut() {
        let mut field = [7u16; 5];
        fill(&mut field, "ab");
        assert_eq!(field, [97, 98, 0, 7, 7]);
        // The last one needs two units.
        fill(&mut field, "abc𝄞");
        assert_eq!(field, [97, 98, 99, 0, 7]);
    }
}
