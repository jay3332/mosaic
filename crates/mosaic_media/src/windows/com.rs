//! COM, as far as it is needed. The bindings have no interfaces for it.

use std::ffi::c_void;
use std::ops::Deref;
use std::ptr::null_mut;
use std::sync::Once;

use windows_sys::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoIncrementMTAUsage};
use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl};

/// A method that isn't used, but has its place in the table.
pub(crate) type Unused = *const c_void;

/// An interface whose object belongs to us. `V` is the table of its methods, and begins with those of `IUnknown`.
pub(crate) struct Com<V: 'static>(*mut &'static V);

// SAFETY: all threads of this crate are in the multithreaded apartment, where objects may be used by any thread. Where an object
// must not be used by two at the same time, only one has it, because this isn't `Sync`.
unsafe impl<V> Send for Com<V> {}

impl<V> Com<V> {
    /// Takes over an object that a function has written to a pointer.
    ///
    /// # Safety
    /// If the result is a success, the pointer must be null or an object that has these methods.
    pub unsafe fn from(result: HRESULT, object: *mut c_void) -> Option<Self> {
        // Not `then_some`: that would drop what must not exist.
        (result >= 0 && !object.is_null()).then(|| Self(object.cast()))
    }

    /// Makes an object of a class.
    ///
    /// # Safety
    /// `V` must be the table of `interface`.
    pub unsafe fn new(class: &GUID, interface: &GUID) -> Option<Self> {
        enter();
        let mut object = null_mut();
        // SAFETY: the pointers are valid, and the caller promises the rest.
        unsafe {
            let result = CoCreateInstance(class, null_mut(), CLSCTX_ALL, interface, &mut object);
            Self::from(result, object)
        }
    }

    pub fn this(&self) -> *mut c_void {
        self.0.cast()
    }
}

impl<V> Deref for Com<V> {
    type Target = V;

    fn deref(&self) -> &V {
        // SAFETY: an object begins with the pointer to its methods, and lives until `drop`.
        unsafe { *self.0 }
    }
}

impl<V> Drop for Com<V> {
    fn drop(&mut self) {
        // SAFETY: every table begins with the methods of `IUnknown`, and the reference is ours.
        unsafe {
            let base: &IUnknown_Vtbl = &**self.0.cast::<&IUnknown_Vtbl>();
            (base.Release)(self.this());
        }
    }
}

/// Lets every thread without an apartment of its own use COM, until the program ends. The one with the windows has its own.
pub(crate) fn enter() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let mut cookie = null_mut();
        // SAFETY: the pointer is valid. The cookie would be needed to take it back.
        unsafe { CoIncrementMTAUsage(&mut cookie) };
    });
}
