//! Objects of ours that the Windows Runtime calls when something happens, on any thread.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{E_NOINTERFACE, E_POINTER, S_OK};
use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl};

use super::com::{Com, is_same};

pub(super) const UNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
/// Says that an object may be called on any thread.
pub(super) const AGILE: GUID = GUID::from_u128(0x94ea2b94_e9cc_49e0_c0ff_ee64ca8f5b90);

/// A `TypedEventHandler`, or another one with two arguments.
#[repr(C)]
struct Handler {
    methods: &'static Methods,
    references: AtomicU32,
    id: GUID,
    call: Box<dyn Fn(*mut c_void, *mut c_void) + Send + Sync>,
}

#[repr(C)]
struct Methods {
    base: IUnknown_Vtbl,
    invoke: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT,
}

static METHODS: Methods = Methods {
    base: IUnknown_Vtbl {
        QueryInterface: query,
        AddRef: add_reference,
        Release: release,
    },
    invoke,
};

/// A handler with this id, which is made from those of the types that it is for. `call` gets both arguments: whom it is about and
/// what the event brings along. Objects among them live until the end of the call, and can be null.
pub(super) fn handler(
    id: u128,
    call: impl Fn(*mut c_void, *mut c_void) + Send + Sync + 'static,
) -> Com<IUnknown_Vtbl> {
    let new = Box::into_raw(Box::new(Handler {
        methods: &METHODS,
        references: AtomicU32::new(1),
        id: GUID::from_u128(id),
        call: Box::new(call),
    }));
    // SAFETY: it begins with these methods, and its only reference goes over.
    unsafe { Com::from(S_OK, new.cast()) }.expect("an object")
}

/// # Safety
/// `this` must come from `handler`, and not be freed yet. All methods below are only called with such objects.
unsafe fn this<'a>(this: *mut c_void) -> &'a Handler {
    // SAFETY: promised by the caller.
    unsafe { &*this.cast::<Handler>() }
}

unsafe extern "system" fn query(
    object: *mut c_void,
    id: *const GUID,
    result: *mut *mut c_void,
) -> HRESULT {
    if result.is_null() {
        return E_POINTER;
    }
    // SAFETY: the caller gives valid pointers.
    unsafe {
        if ![&UNKNOWN, &AGILE, &this(object).id]
            .iter()
            .any(|own| is_same(&*id, own))
        {
            *result = null_mut();
            return E_NOINTERFACE;
        }
        add_reference(object);
        *result = object;
    }
    S_OK
}

unsafe extern "system" fn add_reference(object: *mut c_void) -> u32 {
    // SAFETY: a valid object.
    unsafe { this(object) }
        .references
        .fetch_add(1, Ordering::Relaxed)
        + 1
}

unsafe extern "system" fn release(object: *mut c_void) -> u32 {
    // SAFETY: a valid object. It was made by `Box`, and this is the last reference when there are none left.
    unsafe {
        let left = this(object).references.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            drop(Box::from_raw(object.cast::<Handler>()));
        }
        left
    }
}

unsafe extern "system" fn invoke(
    object: *mut c_void,
    sender: *mut c_void,
    more: *mut c_void,
) -> HRESULT {
    // SAFETY: a valid object.
    (unsafe { this(object) }.call)(sender, more);
    S_OK
}
