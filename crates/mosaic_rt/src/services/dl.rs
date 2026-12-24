//! Libraries of the desktop that are loaded when they are needed, so that programs start without them.

use std::ffi::{CStr, c_void};

/// Functions of a library.
pub(crate) struct Library(*mut c_void);

impl Library {
    /// Opens the first of these that exists. It stays loaded until the program ends.
    pub fn open(files: &[&CStr]) -> Option<Self> {
        files.iter().find_map(|file| {
            // SAFETY: running the constructors of a library of the system is what every program does that is linked with it.
            let library = unsafe { libc::dlopen(file.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
            (!library.is_null()).then_some(Self(library))
        })
    }

    /// The address of a function as a function pointer.
    ///
    /// # Safety
    /// `F` is the type of the function with this name.
    pub unsafe fn get<F: Copy>(&self, name: &CStr) -> Option<F> {
        const { assert!(size_of::<F>() == size_of::<*mut c_void>()) };
        // SAFETY: the library is open.
        let symbol = unsafe { libc::dlsym(self.0, name.as_ptr()) };
        // SAFETY: function pointers are as large as this one, and the caller knows the type.
        (!symbol.is_null()).then(|| unsafe { std::mem::transmute_copy(&symbol) })
    }
}
