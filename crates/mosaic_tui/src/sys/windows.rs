//! The console of Windows, since version 1809 of Windows 10, which understands the same sequences as other terminals.

use std::ffi::c_void;
use std::io;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Once};

use windows_sys::Win32::Foundation::{
    CloseHandle, FILETIME, GlobalFree, HANDLE, INVALID_HANDLE_VALUE, SYSTEMTIME, WAIT_FAILED,
};
use windows_sys::Win32::System::Console::{
    CONSOLE_SCREEN_BUFFER_INFO, CTRL_CLOSE_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT,
    DISABLE_NEWLINE_AUTO_RETURN, ENABLE_EXTENDED_FLAGS, ENABLE_PROCESSED_OUTPUT,
    ENABLE_VIRTUAL_TERMINAL_INPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING, ENABLE_WINDOW_INPUT,
    FlushConsoleInputBuffer, GetConsoleMode, GetConsoleOutputCP, GetConsoleScreenBufferInfo,
    GetStdHandle, INPUT_RECORD, KEY_EVENT, ReadConsoleInputW, STD_ERROR_HANDLE, STD_INPUT_HANDLE,
    STD_OUTPUT_HANDLE, SetConsoleCtrlHandler, SetConsoleMode, SetConsoleOutputCP,
    WINDOW_BUFFER_SIZE_EVENT, WriteConsoleW,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects,
};
use windows_sys::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows_sys::core::BOOL;

use super::{Size, Woken};

const CP_UTF8: u32 = 65001;

/// The terminal is not as the program found it.
static CHANGED: AtomicBool = AtomicBool::new(false);
/// What it was: the modes of input and output, and the encoding.
static INPUT_MODE: AtomicU32 = AtomicU32::new(0);
static OUTPUT_MODE: AtomicU32 = AtomicU32::new(0);
static ENCODING: AtomicU32 = AtomicU32::new(0);
/// Input that nobody has read is dropped then.
static DROPS: AtomicBool = AtomicBool::new(false);
/// Wakes the program.
static EVENT: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static CLEANUP: AtomicPtr<u8> = AtomicPtr::new(null_mut());
static CLEANUP_LEN: AtomicUsize = AtomicUsize::new(0);

/// The console that the program writes to, whichever output that is.
static CONSOLE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

/// Where the program reads and writes.
fn handles() -> (HANDLE, HANDLE) {
    let console = CONSOLE.load(Ordering::Acquire);
    // SAFETY: it has no conditions.
    unsafe {
        let output = match console.is_null() {
            true => GetStdHandle(STD_OUTPUT_HANDLE),
            false => console,
        };
        (GetStdHandle(STD_INPUT_HANDLE), output)
    }
}

/// Which output goes to a console: the standard one, or with `errors` that for mistakes if the standard one is something else.
fn shown_at(errors: bool) -> Option<HANDLE> {
    let all = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE];
    all.into_iter()
        .take(1 + usize::from(errors))
        .map(|which| {
            // SAFETY: it has no conditions.
            unsafe { GetStdHandle(which) }
        })
        .find(|output| {
            let mut mode = 0;
            // SAFETY: the pointer is to a number.
            unsafe { GetConsoleMode(*output, &mut mode) != 0 }
        })
}

fn check(result: BOOL) -> io::Result<()> {
    match result {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

fn write_all(output: HANDLE, bytes: &[u8]) -> io::Result<()> {
    // As characters, it doesn't matter which encoding someone else has chosen.
    let text: Vec<u16> = String::from_utf8_lossy(bytes).encode_utf16().collect();
    let mut rest = &text[..];
    while !rest.is_empty() {
        // Not in the middle of a character.
        let mut len = rest.len().min(16 << 10);
        if len < rest.len() && (0xD800..0xDC00).contains(&rest[len - 1]) {
            len -= 1;
        }
        let mut written = 0;
        // SAFETY: the pointer and the length are those of a part of the slice.
        check(unsafe {
            WriteConsoleW(
                output,
                rest.as_ptr().cast(),
                len as u32,
                &mut written,
                null_mut(),
            )
        })?;
        if written == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        rest = &rest[(written as usize).min(rest.len())..];
    }
    Ok(())
}

/// Consoles there have no programs in the background.
pub(crate) fn is_in_front() -> bool {
    true
}

/// Brings the terminal back to what it was. Does nothing if there is nothing to do.
pub(crate) fn restore() {
    if !CHANGED.swap(false, Ordering::AcqRel) {
        return;
    }
    let (input, output) = handles();
    let (bytes, len) = (
        CLEANUP.load(Ordering::Acquire),
        CLEANUP_LEN.load(Ordering::Acquire),
    );
    if !bytes.is_null() {
        // SAFETY: `set_cleanup` stored the pointer and length of a leaked slice, longer ones after the pointer to them.
        let _ = write_all(output, unsafe { std::slice::from_raw_parts(bytes, len) });
    }
    // SAFETY: they have no conditions; handles that are none give an error.
    unsafe {
        if DROPS.load(Ordering::Acquire) {
            FlushConsoleInputBuffer(input);
        }
        SetConsoleMode(input, INPUT_MODE.load(Ordering::Acquire));
        SetConsoleMode(output, OUTPUT_MODE.load(Ordering::Acquire));
        SetConsoleOutputCP(ENCODING.load(Ordering::Acquire));
    }
}

/// Lets the program look at what happened, such as [`restore`] in another thread.
pub(crate) fn nudge() {
    let event = EVENT.load(Ordering::Acquire);
    if !event.is_null() {
        // SAFETY: an event that is closed already gives an error.
        unsafe { SetEvent(event) };
    }
}

/// Called in a thread of its own when the window closes. The program ends when it returns.
unsafe extern "system" fn control(event: u32) -> BOOL {
    if matches!(
        event,
        CTRL_CLOSE_EVENT | CTRL_LOGOFF_EVENT | CTRL_SHUTDOWN_EVENT
    ) {
        restore();
    }
    0
}

/// Wakes a waiting [`Terminal`] from any thread.
pub(crate) struct Wake {
    event: HANDLE,
    is_set: AtomicBool,
}

// SAFETY: the handle of an event can be used by all threads.
unsafe impl Send for Wake {}
// SAFETY: the same.
unsafe impl Sync for Wake {}

impl Wake {
    pub fn wake(&self) {
        if !self.is_set.swap(true, Ordering::AcqRel) {
            // SAFETY: the event is there as long as this is.
            unsafe { SetEvent(self.event) };
        }
    }

    /// Nobody can tell here until the program reads.
    pub fn is_interrupted(&self) -> bool {
        false
    }
}

impl Drop for Wake {
    fn drop(&mut self) {
        // SAFETY: nobody else has it anymore.
        unsafe { CloseHandle(self.event) };
    }
}

/// The console that the program runs in.
pub(crate) struct Terminal {
    input: HANDLE,
    output: HANDLE,
    wake: Arc<Wake>,
    modes: (u32, u32),
    /// The first half of a character.
    half: Option<u16>,
    resized: bool,
}

impl Terminal {
    /// Whether the output of the program goes to a console, or with `errors` at least that for mistakes.
    pub fn is_there(errors: bool) -> bool {
        shown_at(errors).is_some()
    }

    /// Takes over the console. Nothing is sent to it yet. A program that has all of it needs the standard output there, and input that nobody
    /// reads is dropped in the end.
    pub fn open(full_screen: bool) -> io::Result<Self> {
        let place = shown_at(!full_screen).ok_or(io::ErrorKind::NotFound)?;
        CONSOLE.store(place, Ordering::Release);
        let (input, output) = handles();
        if input == INVALID_HANDLE_VALUE || output == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let (mut input_mode, mut output_mode) = (0, 0);
        // SAFETY: the pointers are to numbers.
        unsafe {
            check(GetConsoleMode(input, &mut input_mode))?;
            check(GetConsoleMode(output, &mut output_mode))?;
        }
        INPUT_MODE.store(input_mode, Ordering::Release);
        OUTPUT_MODE.store(output_mode, Ordering::Release);
        // SAFETY: it has no conditions.
        ENCODING.store(unsafe { GetConsoleOutputCP() }, Ordering::Release);
        // SAFETY: null pointers stand for the usual settings.
        let event = unsafe { CreateEventW(null_mut(), 0, 0, null_mut()) };
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        EVENT.store(event, Ordering::Release);
        DROPS.store(full_screen, Ordering::Release);
        static ONCE: Once = Once::new();
        // SAFETY: the function can be called from any thread.
        ONCE.call_once(|| unsafe {
            SetConsoleCtrlHandler(Some(control), 1);
        });
        Ok(Self {
            input,
            output,
            wake: Arc::new(Wake {
                event,
                is_set: AtomicBool::new(false),
            }),
            modes: (
                ENABLE_VIRTUAL_TERMINAL_INPUT | ENABLE_WINDOW_INPUT | ENABLE_EXTENDED_FLAGS,
                output_mode
                    | ENABLE_PROCESSED_OUTPUT
                    | ENABLE_VIRTUAL_TERMINAL_PROCESSING
                    | DISABLE_NEWLINE_AUTO_RETURN,
            ),
            half: None,
            resized: false,
        })
    }

    /// Whether something brought the console back to what it was, like a panic that the program caught.
    pub fn is_restored(&self) -> bool {
        !CHANGED.load(Ordering::Acquire)
    }

    /// Whether the Backspace key sends Ctrl+H.
    pub fn swaps_erase(&self) -> bool {
        false
    }

    pub fn waker(&self) -> Arc<Wake> {
        self.wake.clone()
    }

    /// Lets the program have every key, and sends something to the console. `cleanup` is sent when all is over.
    pub fn enter(&mut self, bytes: &[u8], cleanup: &[u8]) -> io::Result<()> {
        self.set_cleanup(cleanup);
        CHANGED.store(true, Ordering::Release);
        // SAFETY: they have no conditions.
        unsafe {
            check(SetConsoleMode(self.output, self.modes.1))?;
            check(SetConsoleMode(self.input, self.modes.0))?;
            SetConsoleOutputCP(CP_UTF8);
        }
        self.write(bytes)
    }

    /// Changes what is sent when all is over.
    pub fn set_cleanup(&mut self, bytes: &[u8]) {
        // Another thread may be reading the old one, so it is never freed. This happens a few times at most.
        let bytes: &'static [u8] = bytes.to_vec().leak();
        CLEANUP_LEN.store(0, Ordering::Release);
        CLEANUP.store(bytes.as_ptr().cast_mut(), Ordering::Release);
        CLEANUP_LEN.store(bytes.len(), Ordering::Release);
    }

    pub fn size(&self) -> Size {
        // SAFETY: all zeros are a valid value of this plain structure.
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
        // SAFETY: the pointer is to a structure of that kind.
        let is_known = unsafe { GetConsoleScreenBufferInfo(self.output, &mut info) } != 0;
        let window = info.srWindow;
        let (columns, rows) = (
            i32::from(window.Right) - i32::from(window.Left) + 1,
            i32::from(window.Bottom) - i32::from(window.Top) + 1,
        );
        match is_known && columns > 0 && rows > 0 {
            true => Size {
                columns,
                rows,
                cell: None,
            },
            false => Size {
                columns: 80,
                rows: 24,
                cell: None,
            },
        }
    }

    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.is_restored() {
            // It isn't the program's anymore, and everything is painted again when it is.
            return Ok(());
        }
        write_all(self.output, bytes)
    }

    /// Whether it hasn't taken everything yet. The console always has.
    pub fn is_behind(&self) -> bool {
        false
    }

    /// Lets the console take the rest, of which there never is one.
    pub fn finish(&mut self) -> bool {
        true
    }

    /// Drops what it hasn't taken yet.
    pub fn drop_rest(&mut self) {}

    /// Appends what can be read now.
    pub fn read(&mut self, to: &mut Vec<u8>) -> io::Result<bool> {
        // SAFETY: all zeros are a valid value of this plain structure.
        let mut records: [INPUT_RECORD; 128] = unsafe { std::mem::zeroed() };
        let mut count = 0;
        // SAFETY: the pointer and the length are those of the array.
        check(unsafe {
            ReadConsoleInputW(
                self.input,
                records.as_mut_ptr(),
                records.len() as u32,
                &mut count,
            )
        })?;
        for record in &records[..count as usize] {
            match u32::from(record.EventType) {
                KEY_EVENT => {
                    // SAFETY: the type says which part of the union it is, and any number is valid as a character.
                    let (key, unit) = unsafe {
                        let key = record.Event.KeyEvent;
                        (key, key.uChar.UnicodeChar)
                    };
                    // Characters typed with Alt and digits arrive when Alt goes up.
                    let is_typed = key.bKeyDown != 0 || key.wVirtualKeyCode == 0x12;
                    if unit != 0 && is_typed {
                        for _ in 0..key.wRepeatCount.max(1) {
                            self.take(unit, to);
                        }
                    }
                }
                WINDOW_BUFFER_SIZE_EVENT => self.resized = true,
                _ => {}
            }
        }
        Ok(true)
    }

    /// Appends a character of which only halves may arrive.
    fn take(&mut self, unit: u16, to: &mut Vec<u8>) {
        let units = [self.half.take().unwrap_or(0), unit];
        let units = if units[0] == 0 {
            &units[1..]
        } else {
            &units[..]
        };
        if units.len() == 1 && (0xD800..0xDC00).contains(&unit) {
            self.half = Some(unit);
            return;
        }
        for c in char::decode_utf16(units.iter().copied()).flatten() {
            to.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
        }
    }

    /// Waits until something happens, or some milliseconds have passed.
    pub fn wait(&mut self, ms: Option<f64>) -> io::Result<Woken> {
        if std::mem::take(&mut self.resized) {
            return Ok(Woken {
                resized: true,
                ..Woken::default()
            });
        }
        let ms = ms.map_or(INFINITE, |ms| ms.ceil().clamp(0.0, 1e9) as u32);
        let handles = [self.input, self.wake.event];
        // SAFETY: the pointer is to two handles, which stay open.
        let found = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, ms) };
        if found == WAIT_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(Woken {
            input: found == 0,
            // Only one of them is reported, but both may be there.
            woken: self.wake.is_set.swap(false, Ordering::AcqRel),
            ..Woken::default()
        })
    }

    /// There is no such thing here.
    pub fn can_stop(&self) -> bool {
        false
    }

    /// Does nothing.
    pub fn stop(&mut self) -> Option<i32> {
        None
    }

    /// Ends the program.
    pub fn die(self, signal: i32) {
        restore();
        std::process::exit(128 + signal);
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        restore();
        EVENT.store(null_mut(), Ordering::Release);
    }
}

/// Text as Windows knows it.
const CF_UNICODETEXT: u32 = 13;

/// The clipboard, open as long as this lives.
struct Clipboard;

impl Clipboard {
    fn open() -> Option<Self> {
        // Another program may have it for a moment.
        (0..5).find_map(|n| {
            if n > 0 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            // SAFETY: a null window stands for this thread.
            (unsafe { OpenClipboard(null_mut()) } != 0).then_some(Self)
        })
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: it was opened by this thread.
        unsafe { CloseClipboard() };
    }
}

/// Puts text on the clipboard.
pub(crate) fn write_clipboard(text: &str) {
    let Some(_open) = Clipboard::open() else {
        return;
    };
    // Lines end with two characters there.
    let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the memory is as large as the text, and is locked while it is written. The clipboard owns it if it takes
    // it, and otherwise it is freed.
    unsafe {
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
        if memory.is_null() {
            return;
        }
        let to = GlobalLock(memory).cast::<u16>();
        if !to.is_null() {
            std::ptr::copy_nonoverlapping(units.as_ptr(), to, units.len());
            GlobalUnlock(memory);
            if !SetClipboardData(CF_UNICODETEXT, memory).is_null() {
                return;
            }
        }
        GlobalFree(memory);
    }
}

/// Reads the clipboard.
pub(crate) fn read_clipboard(then: impl FnOnce(Option<String>) + Send + 'static) -> bool {
    then(clipboard_text());
    true
}

fn clipboard_text() -> Option<String> {
    let _open = Clipboard::open()?;
    // SAFETY: the memory belongs to the clipboard, which stays open; it is locked while it is read, and its size says how
    // much of it there is.
    unsafe {
        let memory = GetClipboardData(CF_UNICODETEXT);
        if memory.is_null() {
            return None;
        }
        let from = GlobalLock(memory).cast::<u16>();
        if from.is_null() {
            return None;
        }
        let units = std::slice::from_raw_parts(from, GlobalSize(memory) / 2);
        let len = units.iter().position(|u| *u == 0).unwrap_or(units.len());
        let text = String::from_utf16_lossy(&units[..len]);
        GlobalUnlock(memory);
        Some(text)
    }
}

/// Opens an address in the program that the person prefers for it. False if there is none.
pub(crate) fn open_url(url: &str) -> bool {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, url) = (wide("open"), wide(url));
    // SAFETY: both strings end with a zero, and null pointers stand for nothing.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            url.as_ptr(),
            null_mut(),
            null_mut(),
            SW_SHOWNORMAL,
        )
    };
    // The documentation wants it to be compared like this.
    result as usize > 32
}

pub(crate) fn utc_offset(at: f64) -> f64 {
    /// From 1601 to 1970, in steps of 100 ns.
    const FROM_1601: f64 = 116_444_736_000_000_000.0;
    let utc = (at.floor() * 10_000.0 + FROM_1601).max(0.0) as u64;
    // SAFETY: these only write to the variables here, for which all zeros are valid.
    unsafe {
        let from = FILETIME {
            dwLowDateTime: utc as u32,
            dwHighDateTime: (utc >> 32) as u32,
        };
        let mut parts: SYSTEMTIME = std::mem::zeroed();
        let mut local: SYSTEMTIME = std::mem::zeroed();
        let mut to: FILETIME = std::mem::zeroed();
        let done = FileTimeToSystemTime(&raw const from, &raw mut parts) != 0
            && SystemTimeToTzSpecificLocalTime(null(), &raw const parts, &raw mut local) != 0
            && SystemTimeToFileTime(&raw const local, &raw mut to) != 0;
        if !done {
            return 0.0;
        }
        let local = u64::from(to.dwHighDateTime) << 32 | u64::from(to.dwLowDateTime);
        // Both without the part of a second that the system leaves out.
        ((local as f64 - utc as f64) / 10_000_000.0).round() * 1000.0
    }
}
