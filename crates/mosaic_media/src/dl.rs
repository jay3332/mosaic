//! Libraries that are loaded when the program runs, so that it starts on any system.

use std::ffi::{CStr, c_void};
use std::mem::MaybeUninit;

/// Fills a table of functions, or returns nothing when the library or one of them is missing. The library stays loaded until
/// the program ends.
///
/// # Safety
/// `T` must consist of exactly `N` function pointers whose types match the C functions with these names.
pub(crate) unsafe fn load<T, const N: usize>(file: &CStr, names: &[&CStr; N]) -> Option<T> {
    const { assert!(size_of::<T>() == N * size_of::<*mut c_void>()) };
    // SAFETY: the name is a C string. Running the library's constructors is what a linked program does too.
    let library = unsafe { libc::dlopen(file.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    if library.is_null() {
        return None;
    }
    let mut table = MaybeUninit::<T>::uninit();
    for (i, name) in names.iter().enumerate() {
        // SAFETY: `library` is open and the name is a C string.
        let symbol = unsafe { libc::dlsym(library, name.as_ptr()) };
        if symbol.is_null() {
            return None;
        }
        // SAFETY: the table has room for `N` pointers, as checked above.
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

/// The name of a function as C wants it.
pub(crate) const fn name(text: &'static str) -> &'static CStr {
    match CStr::from_bytes_with_nul(text.as_bytes()) {
        Ok(name) => name,
        Err(_) => panic!("a name ends with a zero"),
    }
}

/// Declares a library as a table of functions, and its `get()`, which loads it once.
macro_rules! library {
    ($name:ident $file:literal { $(fn $f:ident($($t:ty),* $(,)?) $(-> $r:ty)?;)* }) => {
        #[repr(C)]
        #[allow(non_snake_case)]
        struct $name {
            $($f: unsafe extern "C" fn($($t),*) $(-> $r)?,)*
        }

        impl $name {
            fn get() -> Option<&'static Self> {
                static LIBRARY: std::sync::OnceLock<Option<$name>> = std::sync::OnceLock::new();
                LIBRARY.get_or_init(|| {
                    let names = &[$($crate::dl::name(concat!(stringify!($f), "\0")),)*];
                    // SAFETY: the table has one pointer for each name, in this order, and the declarations follow the C headers.
                    unsafe { $crate::dl::load($file, names) }
                }).as_ref()
            }
        }
    };
}
pub(crate) use library;
