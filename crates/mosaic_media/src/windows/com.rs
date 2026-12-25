//! COM, as far as it is needed. The bindings have no interfaces for it.

use std::ffi::c_void;
use std::ops::Deref;
use std::ptr::null_mut;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{E_NOINTERFACE, S_OK};
use windows_sys::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoIncrementMTAUsage};
use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl};

/// What every object is.
pub(crate) const UNKNOWN_ID: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
/// Says that any thread may call it.
pub(crate) const AGILE_ID: GUID = GUID::from_u128(0x94ea2b94_e9cc_49e0_c0ff_ee64ca8f5b90);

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

/// Gives another interface of an object.
///
/// # Safety
/// `V` must begin with the methods of `IUnknown`, and `W` be the table of `id`.
pub(crate) unsafe fn cast<V, W>(object: &Com<V>, id: &GUID) -> Option<Com<W>> {
    let mut other = null_mut();
    // SAFETY: the object lives, and its table begins like this. The caller promises the rest.
    unsafe {
        let base: &IUnknown_Vtbl = &**object.this().cast::<&IUnknown_Vtbl>();
        let result = (base.QueryInterface)(object.this(), id, &mut other);
        Com::from(result, other)
    }
}

/// An object of our own, which Windows calls. `V` is the table of its methods, and `T` is what they need.
#[repr(C)]
pub(crate) struct Object<V: 'static, T> {
    methods: &'static V,
    references: AtomicU32,
    /// Its interfaces, besides the two that all of them have.
    ids: &'static [GUID],
    inner: T,
}

impl<V: 'static, T: Send + Sync + 'static> Object<V, T> {
    /// The first methods of every table for such an object.
    pub const BASE: IUnknown_Vtbl = IUnknown_Vtbl {
        QueryInterface: Self::query,
        AddRef: Self::add,
        Release: Self::release,
    };

    /// # Safety
    /// The table must begin with [`Self::BASE`], and all interfaces must have it.
    pub unsafe fn object(methods: &'static V, ids: &'static [GUID], inner: T) -> Com<V> {
        let object = Box::new(Self {
            methods,
            references: AtomicU32::new(1),
            ids,
            inner,
        });
        // It begins with its table, and its only reference is given away.
        Com(Box::into_raw(object).cast())
    }

    /// What the methods need.
    ///
    /// # Safety
    /// `this` must be such an object that lives as long as the result is used.
    pub unsafe fn inner<'a>(this: *mut c_void) -> &'a T {
        // SAFETY: the caller promises it.
        unsafe { &(*this.cast::<Self>()).inner }
    }

    unsafe extern "system" fn query(
        this: *mut c_void,
        id: *const GUID,
        object: *mut *mut c_void,
    ) -> HRESULT {
        let same = |a: &GUID, b: &GUID| {
            (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
        };
        // SAFETY: Windows gives an object that lives, and valid pointers.
        unsafe {
            let own = (*this.cast::<Self>()).ids;
            let mut known = [UNKNOWN_ID, AGILE_ID].iter().chain(own);
            if known.any(|known| same(known, &*id)) {
                Self::add(this);
                *object = this;
                S_OK
            } else {
                *object = null_mut();
                E_NOINTERFACE
            }
        }
    }

    unsafe extern "system" fn add(this: *mut c_void) -> u32 {
        // SAFETY: the object lives.
        unsafe { &(*this.cast::<Self>()).references }.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn release(this: *mut c_void) -> u32 {
        // SAFETY: the object lives until the last reference is given back, and it was made as a box.
        unsafe {
            let references = &(*this.cast::<Self>()).references;
            let left = references.fetch_sub(1, Ordering::AcqRel) - 1;
            if left == 0 {
                drop(Box::from_raw(this.cast::<Self>()));
            }
            left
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
