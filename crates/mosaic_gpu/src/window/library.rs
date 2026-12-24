//! Libraries that are loaded when they are needed, so that programs start without them.

use std::ffi::{CStr, c_void};

/// A library, which stays loaded until the program ends: drivers don't like to be unloaded.
#[derive(Clone, Copy)]
pub(super) struct Library(*mut c_void);

#[cfg(unix)]
impl Library {
    /// Opens the first of these that exists.
    pub fn open(names: &[&CStr]) -> Option<Self> {
        names.iter().find_map(|name| {
            // SAFETY: the name ends with a zero byte. Constructors of these libraries run in linked programs too.
            let library = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
            (!library.is_null()).then_some(Self(library))
        })
    }

    /// Finds a function, or returns null.
    pub fn find(self, name: &CStr) -> *const c_void {
        // SAFETY: the library is open, and the name ends with a zero byte.
        unsafe { libc::dlsym(self.0, name.as_ptr()) }
    }
}

#[cfg(windows)]
impl Library {
    /// Opens the first of these that is next to the program.
    pub fn open(names: &[&CStr]) -> Option<Self> {
        Self::search(names, 0x200)
    }

    /// Opens one that is part of the system.
    pub fn system(name: &CStr) -> Option<Self> {
        Self::search(&[name], 0x800)
    }

    /// Looks in a single place, so that nobody can put another library with that name in front of it.
    fn search(names: &[&CStr], place: u32) -> Option<Self> {
        names.iter().find_map(|name| {
            // SAFETY: the name ends with a zero byte.
            let library = unsafe { LoadLibraryExA(name.as_ptr(), std::ptr::null_mut(), place) };
            (!library.is_null()).then_some(Self(library))
        })
    }

    /// Finds a function, or returns null.
    pub fn find(self, name: &CStr) -> *const c_void {
        // SAFETY: the library is open, and the name ends with a zero byte.
        unsafe { GetProcAddress(self.0, name.as_ptr()) }
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExA(name: *const std::ffi::c_char, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(library: *mut c_void, name: *const std::ffi::c_char) -> *const c_void;
}

/// Declares a table of functions, those after `optional` being options, with `load(find)`, which returns the name of the
/// first one that is missing.
macro_rules! table {
    ($(#[$doc:meta])* $table:ident { $(fn $name:ident($($t:ty),* $(,)?) $(-> $r:ty)?;)* } optional { $(fn $more:ident($($mt:ty),* $(,)?) $(-> $mr:ty)?;)* }) => {
        $(#[$doc])*
        #[allow(non_snake_case)]
        #[derive(Clone, Copy)]
        #[repr(C)]
        struct $table {
            $($name: unsafe extern "system" fn($($t),*) $(-> $r)?,)*
            $($more: Option<unsafe extern "system" fn($($mt),*) $(-> $mr)?>,)*
        }

        impl $table {
            /// Finds all functions, or says which one is missing.
            ///
            /// # Safety
            /// `find` must return null or the function with this name, whose type must be as declared.
            unsafe fn load(find: &mut dyn FnMut(&std::ffi::CStr) -> *const std::ffi::c_void) -> Result<Self, String> {
                // SAFETY: the caller promises that the functions have these types. Those that aren't options were found.
                unsafe { $crate::names::fill!($table, find, $($name)*, optional $($more)*) }
            }
        }
    };
}
pub(super) use table;
