//! Libraries that are loaded when the program runs, so that it starts on any system.

use std::ffi::{CStr, c_void};
use std::mem::MaybeUninit;

/// Fills a table of functions, or returns nothing when the library or one of them is missing. The library stays loaded until
/// the program ends. Each name ends with a zero: one text for all of them is smaller than a list.
///
/// # Safety
/// `T` must consist of exactly one function pointer for each name, whose type matches the C function.
pub(crate) unsafe fn load<T>(file: &CStr, names: &str) -> Option<T> {
    const { assert!(align_of::<T>() == align_of::<*mut c_void>()) };
    let mut names = names.as_bytes();
    // SAFETY: the name is a C string. Running the library's constructors is what a linked program does too.
    let library = unsafe { libc::dlopen(file.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    if library.is_null() {
        return None;
    }
    let mut table = MaybeUninit::<T>::uninit();
    for i in 0..size_of::<T>() / size_of::<*mut c_void>() {
        let name = CStr::from_bytes_until_nul(names).ok()?;
        names = &names[name.to_bytes_with_nul().len()..];
        // SAFETY: `library` is open, and the name is a C string.
        let symbol = unsafe { libc::dlsym(library, name.as_ptr()) };
        if symbol.is_null() {
            return None;
        }
        // SAFETY: the table has room for so many pointers.
        unsafe {
            table
                .as_mut_ptr()
                .cast::<*mut c_void>()
                .add(i)
                .write(symbol)
        };
    }
    // SAFETY: every pointer was written and none is null.
    Some(unsafe { table.assume_init() })
}

/// Declares a library as a table of functions, and its `get()`, which loads it when it is needed first.
macro_rules! library {
    ($name:ident $file:literal { $(fn $f:ident($($t:ty),* $(,)?) $(-> $r:ty)?;)* }) => {
        #[repr(C)]
        #[allow(non_snake_case)]
        struct $name {
            $($f: unsafe extern "C" fn($($t),*) $(-> $r)?,)*
        }

        impl $name {
            fn get() -> Option<&'static Self> {
                use std::sync::atomic::{AtomicPtr, Ordering};
                static LIBRARY: AtomicPtr<$name> = AtomicPtr::new(std::ptr::null_mut());
                // SAFETY: it is null, or a table that is never given back.
                if let Some(library) = unsafe { LIBRARY.load(Ordering::Acquire).as_ref() } {
                    return Some(library);
                }
                let names = concat!($(stringify!($f), "\0"),*);
                // SAFETY: the table has one pointer for each name, in this order, and the declarations follow the C headers.
                let library: Self = unsafe { $crate::dl::load($file, names) }?;
                let library = Box::into_raw(Box::new(library));
                let first = LIBRARY.compare_exchange(
                    std::ptr::null_mut(),
                    library,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
                let library = match first {
                    Ok(_) => library,
                    // Another thread was here at the same time, and has the same table.
                    Err(first) => {
                        // SAFETY: it is from the box above, and nobody else has seen it.
                        drop(unsafe { Box::from_raw(library) });
                        first
                    }
                };
                // SAFETY: as above.
                unsafe { library.as_ref() }
            }
        }
    };
}
pub(crate) use library;
