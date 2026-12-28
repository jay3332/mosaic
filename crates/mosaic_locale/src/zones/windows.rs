//! ICU, which Windows has had as `icu.dll` since version 1903.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

/// `ucal_getCanonicalTimeZoneID`, which also says whether it knows the name.
type Known = unsafe extern "C" fn(*const u16, i32, *mut u16, i32, *mut i8, *mut i32) -> i32;
type Open = unsafe extern "C" fn(*const u16, i32, *const c_char, i32, *mut i32) -> *mut c_void;
type SetMillis = unsafe extern "C" fn(*mut c_void, f64, *mut i32);
type Get = unsafe extern "C" fn(*const c_void, i32, *mut i32) -> i32;
type Close = unsafe extern "C" fn(*mut c_void);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

struct Icu {
    known: Known,
    open: Open,
    set_millis: SetMillis,
    get: Get,
    close: Close,
}

/// `None` before Windows 10 1903.
fn icu() -> Option<&'static Icu> {
    /// `LOAD_LIBRARY_SEARCH_SYSTEM32`
    const OF_SYSTEM: u32 = 0x800;
    static ICU: OnceLock<Option<Icu>> = OnceLock::new();
    ICU.get_or_init(|| {
        let name: Vec<u16> = "icu.dll\0".encode_utf16().collect();
        // SAFETY: the name ends with 0, and only the folder of the system is searched.
        let library = unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), OF_SYSTEM) };
        if library.is_null() {
            return None;
        }
        let find = |name: &CStr| {
            // SAFETY: the library stays loaded for as long as the program runs.
            let found = unsafe { GetProcAddress(library, name.as_ptr()) };
            (!found.is_null()).then_some(found)
        };
        // SAFETY: these are the types that `icu.h` of Windows gives these functions.
        unsafe {
            Some(Icu {
                known: std::mem::transmute::<*mut c_void, Known>(find(
                    c"ucal_getCanonicalTimeZoneID",
                )?),
                open: std::mem::transmute::<*mut c_void, Open>(find(c"ucal_open")?),
                set_millis: std::mem::transmute::<*mut c_void, SetMillis>(find(c"ucal_setMillis")?),
                get: std::mem::transmute::<*mut c_void, Get>(find(c"ucal_get")?),
                close: std::mem::transmute::<*mut c_void, Close>(find(c"ucal_close")?),
            })
        }
    })
    .as_ref()
}

pub(super) fn offset(zone: &str, at: f64) -> Option<f64> {
    /// Fields of a calendar: the usual offset, and what summer adds.
    const FIELDS: [i32; 2] = [15, 16];
    const GREGORIAN: i32 = 1;
    let icu = icu()?;
    let name: Vec<u16> = zone.encode_utf16().collect();
    let length = i32::try_from(name.len()).ok()?;
    // Above 0 it is a mistake.
    let mut status = 0;
    let (mut other, mut is_known) = ([0_u16; 128], 0_i8);
    // SAFETY: all lengths are those of the lists here, and the calendar is closed once, after its last use.
    unsafe {
        (icu.known)(
            name.as_ptr(),
            length,
            other.as_mut_ptr(),
            other.len() as i32,
            &raw mut is_known,
            &raw mut status,
        );
        // It takes `GMT+3:15` too, which no other system does.
        if status > 0 || is_known == 0 {
            return None;
        }
        let calendar = (icu.open)(name.as_ptr(), length, null(), GREGORIAN, &raw mut status);
        if status > 0 || calendar.is_null() {
            return None;
        }
        (icu.set_millis)(calendar, at, &raw mut status);
        let parts = FIELDS.map(|field| (icu.get)(calendar, field, &raw mut status));
        (icu.close)(calendar);
        (status <= 0).then(|| f64::from(parts[0] + parts[1]))
    }
}
