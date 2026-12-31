//! What a program says when it stops, and warnings.

use std::borrow::Cow;
use std::ffi::c_char;
use std::fmt::Write;
use std::sync::OnceLock;
#[cfg(not(target_family = "wasm"))]
use std::sync::{Mutex, PoisonError};

use crate::abi::{App, c_text};

/// The exit code of a program that had to stop: "internal software error" in `sysexits.h`.
#[cfg(not(target_family = "wasm"))]
pub(crate) const STOPPED: i32 = 70;

/// Takes out what the service `secrets` keeps. Set by its first use, so that nothing of it is in other programs.
pub(crate) static HIDE: OnceLock<fn(&str) -> String> = OnceLock::new();

/// What makes voices and players silent that would go on after the program. Each is there after the first use of its service, for the same reason.
#[cfg(not(target_family = "wasm"))]
static HUSH: Mutex<Vec<fn()>> = Mutex::new(Vec::new());

/// Has `silence` called when the program stops. That can be in the middle of a call of the same service, so it must not wait for one.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn at_stop(silence: fn()) {
    let mut all = HUSH.lock().unwrap_or_else(PoisonError::into_inner);
    if !all
        .iter()
        .any(|other| std::ptr::fn_addr_eq(*other, silence))
    {
        all.push(silence);
    }
}

/// For ends of the program that nothing waits for.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn hush() {
    let all = HUSH.lock().unwrap_or_else(PoisonError::into_inner).clone();
    for silence in all {
        silence();
    }
}

/// A text as it may leave the program.
pub(crate) fn told(text: &str) -> Cow<'_, str> {
    match HIDE.get() {
        Some(hide) => Cow::Owned(hide(text)),
        None => Cow::Borrowed(text),
    }
}

fn say(line: &str) {
    let line = &*told(line);
    #[cfg(not(any(target_family = "wasm", target_os = "android")))]
    {
        use std::io::Write;
        // Nobody may be there to read it.
        let _ = writeln!(std::io::stderr(), "{line}");
    }
    #[cfg(target_family = "wasm")]
    crate::front::web::print(line);
    #[cfg(target_os = "android")]
    crate::services::android::log(line);
}

fn place(file: &str, line: u32) -> String {
    if file.is_empty() {
        String::new()
    } else {
        format!(", at {file}:{line}")
    }
}

/// Says why the program stops, and ends it.
///
/// # Safety
/// `code` and `file` are C strings, `file` may be null, and there are as many `bytes` at `message`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_stopped(
    code: *const c_char,
    message: *const c_char,
    bytes: usize,
    file: *const c_char,
    line: u32,
    turn: u32,
) -> ! {
    // SAFETY: the caller promises it.
    let (code, message, file) = unsafe {
        let message = std::slice::from_raw_parts(message.cast::<u8>(), bytes);
        (c_text(code), String::from_utf8_lossy(message), c_text(file))
    };
    let mut text = format!("stopped: {code}: {message}{}", place(file, line));
    if turn > 0 {
        let _ = write!(text, " in turn {turn}");
    }
    #[cfg(feature = "test-host")]
    crate::test_host::note_stop(code, &text);
    end_with(code, &text)
}

/// Something of the library is why the program can't go on.
pub(crate) fn stop(code: &str, message: &str) -> ! {
    let turn = crate::core::turn();
    let text = format!("stopped: {code}: {message} in turn {turn}");
    #[cfg(feature = "test-host")]
    crate::test_host::note_stop(code, &text);
    end_with(code, &text)
}

#[cfg_attr(not(feature = "embed"), allow(unused_variables))]
fn end_with(code: &str, text: &str) -> ! {
    // A terminal goes back to how it was first, so that the text can be read.
    crate::front::leave();
    say(text);
    #[cfg(not(target_family = "wasm"))]
    hush();
    #[cfg(feature = "embed")]
    crate::embed::stopped(code, &told(text));
    #[cfg(feature = "kernels")]
    crate::kernels::close();
    #[cfg(not(target_family = "wasm"))]
    std::process::exit(STOPPED);
    #[cfg(target_family = "wasm")]
    std::process::abort();
}

/// Something that people should know of.
///
/// # Safety
/// All are C strings; `file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_warned(
    code: *const c_char,
    message: *const c_char,
    file: *const c_char,
    line: u32,
) {
    // SAFETY: the caller promises it.
    let (code, message, file) = unsafe { (c_text(code), c_text(message), c_text(file)) };
    say(&format!("{code}: {message}{}", place(file, line)));
}

/// The same from the library, also from other threads.
pub(crate) fn warn(code: &str, message: &str) {
    say(&format!("{code}: {message}"));
}

/// The same about a place in the source.
pub(crate) fn warn_at(code: &str, message: &str, app: &App, at: u32) {
    let file = (!app.files.is_null()).then(|| {
        // SAFETY: the list has every file that a place names.
        unsafe { c_text(*app.files.add((at >> 20) as usize)) }
    });
    let at = place(file.unwrap_or_default(), at & 0xF_FFFF);
    say(&format!("{code}: {message}{at}"));
}

/// The same as [`warn`], but only on the main thread. A program in a terminal has it for itself: the line is there when it ends.
pub(crate) fn warn_here(code: &str, message: &str) {
    if crate::front::has_cells() {
        crate::front::print(&format!("{code}: {message}"));
    } else {
        warn(code, message);
    }
}

/// The same as [`stack_end`] for a thread that was just made with so many bytes.
pub(crate) fn stack_end_of(size: usize) -> *const c_char {
    let local = 0u8;
    let here = std::ptr::from_ref(&local) as usize;
    here.saturating_sub(size.saturating_sub(256 << 10)) as *const c_char
}

/// Lets a thread run only when the window has nothing to do, if there aren't enough processors.
pub(crate) fn behind_the_window() {
    // On Linux and Android this is about the thread alone, and elsewhere about the whole program.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    // SAFETY: changes nothing but the order in which threads get a processor.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 5);
    }
}

/// The lowest address of the stack that programs may use, with room left for this library. Null if it isn't known.
pub(crate) fn stack_end() -> *const c_char {
    /// For the library's own functions, and those of the system that draw a window or load a font.
    #[cfg(not(target_family = "wasm"))]
    const ROOM: usize = 256 << 10;
    /// More than this isn't used, even if there is no limit.
    #[cfg(unix)]
    const MOST: usize = 64 << 20;
    #[cfg(unix)]
    {
        let local = 0u8;
        let here = std::ptr::from_ref(&local) as usize;
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: only writes to `limit`.
        if unsafe { libc::getrlimit(libc::RLIMIT_STACK, &raw mut limit) } != 0 {
            return std::ptr::null();
        }
        // The first page or so is in use already.
        let size = usize::try_from(limit.rlim_cur).unwrap_or(MOST).min(MOST);
        here.saturating_sub(size.saturating_sub(ROOM)) as *const c_char
    }
    #[cfg(windows)]
    {
        let (mut low, mut high) = (0, 0);
        // SAFETY: only writes to both.
        unsafe {
            windows_sys::Win32::System::Threading::GetCurrentThreadStackLimits(
                &raw mut low,
                &raw mut high,
            );
        }
        (low + ROOM) as *const c_char
    }
    #[cfg(target_family = "wasm")]
    {
        /// Enough for what the library keeps there.
        const ROOM: usize = 64 << 10;
        unsafe extern "C" {
            static __stack_low: c_char;
        }
        (&raw const __stack_low).wrapping_add(ROOM)
    }
}
