//! The library that finds the drivers, which is loaded when it is needed, so that programs start without it.

use std::ffi::{CStr, c_void};

/// Names that it has on different systems.
const NAMES: &[&CStr] = if cfg!(windows) {
    &[c"vulkan-1.dll"]
} else {
    &[c"libvulkan.so.1", c"libvulkan.so"]
};

/// The library, which stays loaded until the program ends: drivers don't like to be unloaded.
#[derive(Clone, Copy)]
pub struct Library(*mut c_void);

impl Library {
    /// Opens it, if it is there.
    pub fn open() -> Option<Self> {
        NAMES.iter().find_map(|name| Self::named(name))
    }

    /// Opens a library by its name, or by the place where it is.
    pub fn named(name: &CStr) -> Option<Self> {
        let library = open(name);
        (!library.is_null()).then_some(Self(library))
    }

    /// Finds a function, or returns null.
    pub fn find(self, name: &CStr) -> *const c_void {
        // SAFETY: the library is open, and the name ends with a zero byte.
        unsafe {
            #[cfg(unix)]
            return libc::dlsym(self.0, name.as_ptr());
            #[cfg(windows)]
            return GetProcAddress(self.0, name.as_ptr());
        }
    }
}

#[cfg(unix)]
fn open(name: &CStr) -> *mut c_void {
    // SAFETY: the name ends with a zero byte. What runs when this library is loaded runs in programs that are linked with it too.
    unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) }
}

/// Only looks into the folder of the system, so that nobody can put another library with that name next to the program.
#[cfg(windows)]
fn open(name: &CStr) -> *mut c_void {
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
    // SAFETY: the name ends with a zero byte.
    unsafe {
        LoadLibraryExA(
            name.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExA(name: *const std::ffi::c_char, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(library: *mut c_void, name: *const std::ffi::c_char) -> *const c_void;
}
