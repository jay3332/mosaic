//! Clicks on notifications of earlier runs, and of those that the system has shown at their time: the system calls an object of the program, and starts
//! the program for that if it doesn't run. Whoever installs the program writes into the registry which class that is: see
//! [`Shell::hear_places`](crate::Shell::hear_places).

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::{Arc, OnceLock};

use windows_sys::Win32::Foundation::{E_NOINTERFACE, E_POINTER, S_OK};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl, PCWSTR};

use super::com::is_same;
use super::handler::{AGILE, UNKNOWN};
use super::notes::{Shared, clicked};
use super::{from_wide, wide};

const FACTORY: GUID = GUID::from_u128(0x00000001_0000_0000_c000_000000000046);
/// `INotificationActivationCallback`
const CALLBACK: GUID = GUID::from_u128(0x53e31837_6600_4a81_9395_75cffe746f94);

/// `CLASS_E_NOAGGREGATION`
const NO_PARTS: HRESULT = 0x8004_0110_u32 as i32;

#[link(name = "ole32")]
unsafe extern "system" {
    fn CLSIDFromString(text: PCWSTR, id: *mut GUID) -> HRESULT;
    fn CoRegisterClassObject(
        class: *const GUID,
        object: *mut c_void,
        context: u32,
        flags: u32,
        number: *mut u32,
    ) -> HRESULT;
}

/// Where clicks go.
static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

/// The class that the registry has for the program with this id. None for a program that nobody has installed.
pub(super) fn class(id: &str) -> Option<GUID> {
    let mut places = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter();
    places.find_map(|place| class_in(place, id))
}

fn class_in(place: HKEY, id: &str) -> Option<GUID> {
    let key = wide(&format!(r"Software\Classes\AppUserModelId\{id}"));
    let value = wide("CustomActivator");
    let mut text = [0_u16; 64];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: strings that end with zero, and room for as many bytes as `size` says.
    let result = unsafe {
        RegGetValueW(
            place,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            text.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    if result != 0 {
        return None;
    }
    let mut id = GUID::from_u128(0);
    let text = wide(&from_wide(&text));
    // SAFETY: a string that ends with zero, and a place for the result.
    (unsafe { CLSIDFromString(text.as_ptr(), &raw mut id) } >= 0).then_some(id)
}

/// Has the system call the program for this class from now on, on threads of its own. The thread that calls this has to go on.
pub(super) fn hear(class: &GUID, shared: Arc<Shared>) {
    const LOCAL_SERVER: u32 = 4;
    const MULTIPLE_USE: u32 = 1;
    let _ = SHARED.set(shared);
    // SAFETY: the object is always there.
    unsafe {
        CoRegisterClassObject(
            class,
            (&raw const MAKER).cast_mut().cast(),
            LOCAL_SERVER,
            MULTIPLE_USE,
            &mut 0,
        )
    };
}

/// An object without contents, of which there is one. So nobody counts who has it.
#[repr(C)]
struct Object<V: 'static>(&'static V);

static MAKER: Object<Factory> = Object(&Factory {
    base: IUnknown_Vtbl {
        QueryInterface: find_maker,
        AddRef: count,
        Release: count,
    },
    make,
    keep,
});

static HEARER: Object<Callback> = Object(&Callback {
    base: IUnknown_Vtbl {
        QueryInterface: find_hearer,
        AddRef: count,
        Release: count,
    },
    activate,
});

/// `IClassFactory`
#[repr(C)]
struct Factory {
    base: IUnknown_Vtbl,
    make: unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        *const GUID,
        *mut *mut c_void,
    ) -> HRESULT,
    keep: unsafe extern "system" fn(*mut c_void, i32) -> HRESULT,
}

#[repr(C)]
struct Callback {
    base: IUnknown_Vtbl,
    activate: unsafe extern "system" fn(*mut c_void, PCWSTR, PCWSTR, *const c_void, u32) -> HRESULT,
}

unsafe extern "system" fn count(_: *mut c_void) -> u32 {
    1
}

/// Gives the object if it is asked for one of its interfaces.
///
/// # Safety
/// Those of the system: `id` is there, and `result` is a place for a pointer or null.
unsafe fn find(
    object: *mut c_void,
    own: &GUID,
    id: *const GUID,
    result: *mut *mut c_void,
) -> HRESULT {
    if result.is_null() {
        return E_POINTER;
    }
    // SAFETY: the caller promises it.
    unsafe {
        let is_there = [&UNKNOWN, &AGILE, own].iter().any(|own| is_same(&*id, own));
        *result = if is_there { object } else { null_mut() };
        if is_there { S_OK } else { E_NOINTERFACE }
    }
}

unsafe extern "system" fn find_maker(
    object: *mut c_void,
    id: *const GUID,
    result: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: the system keeps the rules of this method.
    unsafe { find(object, &FACTORY, id, result) }
}

unsafe extern "system" fn find_hearer(
    object: *mut c_void,
    id: *const GUID,
    result: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: the same.
    unsafe { find(object, &CALLBACK, id, result) }
}

unsafe extern "system" fn make(
    _: *mut c_void,
    around: *mut c_void,
    id: *const GUID,
    result: *mut *mut c_void,
) -> HRESULT {
    if !around.is_null() {
        return NO_PARTS;
    }
    // SAFETY: the same.
    unsafe { find((&raw const HEARER).cast_mut().cast(), &CALLBACK, id, result) }
}

unsafe extern "system" fn keep(_: *mut c_void, _: i32) -> HRESULT {
    S_OK
}

/// The user has clicked a notification, or a button of one.
unsafe extern "system" fn activate(
    _: *mut c_void,
    _id: PCWSTR,
    words: PCWSTR,
    _inputs: *const c_void,
    _count: u32,
) -> HRESULT {
    if let Some(shared) = SHARED.get()
        && !words.is_null()
    {
        // SAFETY: a string that ends with zero.
        let words = unsafe {
            let length = (0..).take_while(|&i| *words.add(i) != 0).count();
            std::slice::from_raw_parts(words, length)
        };
        clicked(shared, &String::from_utf16_lossy(words));
    }
    S_OK
}
