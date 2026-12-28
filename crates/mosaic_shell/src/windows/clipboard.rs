//! Text on the clipboard, and what is common to all its forms.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::time::Duration;

use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL, HWND};
use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

use super::wide;

/// The clipboard while it is ours.
pub(super) struct Open;

impl Open {
    /// Another program may have it open for a moment, so this is tried as often, with a pause of 5 ms.
    pub(super) fn new(owner: HWND, tries: u32) -> Option<Self> {
        for _ in 0..tries {
            // SAFETY: the window is ours.
            if unsafe { OpenClipboard(owner) } != 0 {
                return Some(Self);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    /// Takes the clipboard over from whoever has it.
    pub(super) fn empty(&self) {
        // SAFETY: it is open.
        unsafe { EmptyClipboard() };
    }

    /// What is there in this format. The program that has it may take long.
    pub(super) fn get<R>(&self, format: u32, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
        // SAFETY: the clipboard is open, and keeps the memory until it is closed.
        unsafe { with_bytes(GetClipboardData(format), f) }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: it is open.
        unsafe { CloseClipboard() };
    }
}

/// Reads memory that another program has filled. What it says about itself isn't to be trusted, only this length.
///
/// # Safety
/// It must be null or memory of the system.
pub(super) unsafe fn with_bytes<R>(memory: HGLOBAL, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    if memory.is_null() {
        return None;
    }
    // SAFETY: promised by the caller. The memory is unlocked after use, and is as large as the system says.
    unsafe {
        let start = GlobalLock(memory).cast::<u8>();
        if start.is_null() {
            return None;
        }
        let result = f(std::slice::from_raw_parts(start, GlobalSize(memory)));
        GlobalUnlock(memory);
        Some(result)
    }
}

/// Puts memory with these bytes on the clipboard, which must be open, or be asking us for this format.
pub(super) fn put(format: u32, bytes: &[u8]) {
    // There is no memory without any.
    let bytes = if bytes.is_empty() { &[0] } else { bytes };
    // SAFETY: the memory is as large as the bytes, and belongs to the system when it accepts it.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        let to = GlobalLock(memory).cast::<u8>();
        if to.is_null() {
            return;
        }
        to.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        GlobalUnlock(memory);
        if SetClipboardData(format, memory).is_null() {
            GlobalFree(memory);
        }
    }
}

fn units(bytes: &[u8]) -> impl Iterator<Item = u16> {
    let pairs = bytes.as_chunks::<2>().0.iter();
    pairs.map(|&two| u16::from_le_bytes(two))
}

/// The bytes of these characters.
pub(super) fn bytes_of(units: &[u16]) -> &[u8] {
    // SAFETY: numbers without gaps between them.
    unsafe { std::slice::from_raw_parts(units.as_ptr().cast(), size_of_val(units)) }
}

/// `CF_UNICODETEXT`, up to a zero.
pub(super) fn text(bytes: &[u8]) -> String {
    let characters = char::decode_utf16(units(bytes).take_while(|&c| c != 0));
    let text: String = characters
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect();
    text.replace("\r\n", "\n")
}

/// Other programs expect both characters at the end of a line.
pub(super) fn from_text(text: &str) -> Vec<u16> {
    wide(&text.replace("\r\n", "\n").replace('\n', "\r\n"))
}

/// `CF_HDROP`. Not read with `DragQueryFileW`, which believes what is written there.
pub(super) fn files(bytes: &[u8]) -> Vec<PathBuf> {
    // Where the names begin, and whether they are in UTF-16.
    let Some((start, is_wide)) = bytes.first_chunk::<4>().zip(bytes.get(16..20)) else {
        return Vec::new();
    };
    let names = bytes.get(u32::from_le_bytes(*start) as usize..);
    let names = names.unwrap_or_default();
    let names: Vec<u16> = if is_wide == [0; 4] {
        // Of old programs, in the encoding of the system. No character becomes more than one unit.
        let mut units = vec![0; names.len()];
        let len = i32::try_from(names.len()).unwrap_or(0);
        // SAFETY: both are as long as is said.
        unsafe { MultiByteToWideChar(CP_ACP, 0, names.as_ptr(), len, units.as_mut_ptr(), len) };
        units
    } else {
        units(names).collect()
    };
    names
        .split(|&c| c == 0)
        .take_while(|name| !name.is_empty())
        .map(|name| OsString::from_wide(name).into())
        .collect()
}

/// How often the main thread tries to open it, which waits meanwhile.
const TRIES: u32 = 10;

pub(super) fn read(owner: HWND) -> Option<String> {
    Open::new(owner, TRIES)?.get(CF_UNICODETEXT.into(), text)
}

pub(super) fn write(owner: HWND, text: &str) {
    let text = from_text(text);
    if let Some(open) = Open::new(owner, TRIES) {
        open.empty();
        put(CF_UNICODETEXT.into(), bytes_of(&text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_of_files_are_not_trusted() {
        let list = |start: u32, is_wide: u8, names: &[u8]| {
            let mut bytes = vec![0; 20];
            bytes[..4].copy_from_slice(&start.to_le_bytes());
            bytes[16] = is_wide;
            files(&[&bytes, names].concat())
        };
        let two = [r"C:\a".into(), r"D:\ü".into()] as [PathBuf; 2];
        let names = wide("C:\\a|D:\\ü|").map_zeros();
        assert_eq!(list(20, 1, bytes_of(&names)), two);
        // Without the zeros at the end, and with half a character.
        assert_eq!(list(20, 1, &bytes_of(&names)[..19]), two);
        assert_eq!(
            list(20, 0, b"C:\\a\0D:\\b\0\0x"),
            [r"C:\a", r"D:\b"].map(PathBuf::from)
        );
        assert_eq!(list(u32::MAX, 1, b"a\0"), [] as [PathBuf; 0]);
        assert_eq!(list(21, 1, b"a"), [] as [PathBuf; 0]);
        assert_eq!(files(&[20, 0, 0]), [] as [PathBuf; 0]);
    }

    trait Zeros {
        fn map_zeros(self) -> Self;
    }

    impl Zeros for Vec<u16> {
        fn map_zeros(self) -> Self {
            let bar = u16::from(b'|');
            self.into_iter()
                .map(|c| if c == bar { 0 } else { c })
                .collect()
        }
    }

    #[test]
    fn text_ends_with_a_zero_or_the_memory() {
        assert_eq!(text(bytes_of(&from_text("a\nü\r\n😀"))), "a\nü\n😀");
        assert_eq!(text(b"a\0b\0\0"), "ab");
        assert_eq!(text(b""), "");
    }
}
