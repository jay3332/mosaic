//! Libraries of the desktop, loaded when the program runs: it starts on any Linux system, with X11, with Wayland, or with neither.

use std::ffi::{CStr, c_void};
use std::mem::MaybeUninit;

use crate::shell::Error;

/// Opens the first of these that exists. It stays loaded until the program ends.
pub(crate) fn open(files: &[&CStr]) -> Option<*mut c_void> {
    files.iter().find_map(|file| {
        // SAFETY: the name is a C string. Running the library's constructors is what a linked program does too.
        let library = unsafe { libc::dlopen(file.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        (!library.is_null()).then_some(library)
    })
}

/// Fills a table of functions, or returns nothing when one is missing.
///
/// # Safety
/// `T` must consist of exactly `N` function pointers whose types match the C functions with these names.
pub(crate) unsafe fn load<T, const N: usize>(files: &[&CStr], names: &[&CStr; N]) -> Option<T> {
    const { assert!(size_of::<T>() == N * size_of::<*mut c_void>()) };
    let library = open(files)?;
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

/// Why a library that nothing works without couldn't be loaded, right after that was tried.
pub(crate) fn missing(library: &str) -> Error {
    if cfg!(target_feature = "crt-static") {
        return Error::new(format!(
            "{library} can't be loaded, because this program is linked statically: build it with -C target-feature=-crt-static"
        ));
    }
    // SAFETY: the text is valid until the next call of a function of this family, and it is copied before.
    let reason = unsafe {
        let text = libc::dlerror();
        (!text.is_null()).then(|| CStr::from_ptr(text).to_string_lossy().into_owned())
    };
    Error::new(format!(
        "{library} can't be loaded: {}",
        reason.as_deref().unwrap_or("it is too old")
    ))
}

/// Declares a library as a table of functions with a `load` function.
macro_rules! library {
    ($(#[$doc:meta])* $name:ident [$($file:literal),+] { $(fn $f:ident($($t:ty),* $(,)?) $(-> $r:ty)?;)* } $(variadic { $($vf:ident: $vt:ty,)* })?) => {
        $(#[$doc])*
        #[repr(C)]
        #[allow(non_snake_case)]
        pub(crate) struct $name {
            $(pub $f: unsafe extern "C" fn($($t),*) $(-> $r)?,)*
            $($(pub $vf: $vt,)*)?
        }

        impl $name {
            /// Loads the library, or returns nothing when it is missing or too old.
            pub(crate) fn load() -> Option<Self> {
                #[allow(unused_mut)]
                let names = &[$($crate::platform::dl::name(concat!(stringify!($f), "\0")),)* $($($crate::platform::dl::name(concat!(stringify!($vf), "\0")),)*)?];
                // SAFETY: the table has one pointer for each name, in this order, and the declarations follow the C headers.
                unsafe { $crate::platform::dl::load(&[$($file),+], names) }
            }
        }
    };
}
pub(crate) use library;

/// A name from the `library` macro, which ends them with a zero byte.
pub(crate) const fn name(text: &'static str) -> &'static CStr {
    match CStr::from_bytes_with_nul(text.as_bytes()) {
        Ok(name) => name,
        Err(_) => panic!("a name with a zero byte inside"),
    }
}
