//! What Mosaic uses of Vulkan, with the names of its C headers: types without `Vk` in front, numbers without `VK_`, and members in the way of Rust.
//!
//! `tools/vk.py` writes these names from the registry of Vulkan. Every structure has a `Default`, in which the first number says what it is, as
//! Vulkan wants it, and everything else is zero.

#![allow(missing_docs)]

use std::ffi::{CStr, c_void};

pub use names::*;

/// Things of Vulkan: addresses, or numbers with 64 bits on every system.
macro_rules! handles {
    ($($name:ident($number:ty);)*) => {$(
        #[repr(transparent)]
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct $name(pub $number);

        impl $name {
            pub const NULL: Self = Self(0);
        }
    )*};
}

macro_rules! structures {
    ($($kind:ident $name:ident $(= $number:literal)? { $($member:ident: $ty:ty),* $(,)? })*) => {$(
        #[repr(C)]
        #[derive(Clone, Copy)]
        pub $kind $name { $(pub $member: $ty,)* }

        impl Default for $name {
            fn default() -> Self {
                // SAFETY: there are only numbers, addresses, and functions that may be missing in it. All of these can be zero.
                #[allow(unused_mut)]
                let mut all: Self = unsafe { std::mem::zeroed() };
                $(all.s_type = $number;)?
                all
            }
        }
    )*};
}

/// Tables of functions, which are found by their names.
macro_rules! tables {
    ($($table:ident { $($name:ident($($ty:ty),*) $(-> $result:ty)?;)* })*) => {$(
        #[allow(non_snake_case)]
        #[derive(Clone, Copy)]
        #[repr(C)]
        pub struct $table { $(pub $name: unsafe extern "system" fn($($ty),*) $(-> $result)?,)* }

        impl $table {
            /// Finds all of these functions, or says which one is missing.
            ///
            /// # Safety
            /// `find` must return null or the function of Vulkan with that name, which must stay valid.
            pub unsafe fn load(
                find: &mut dyn FnMut(&std::ffi::CStr) -> *const c_void,
            ) -> Result<Self, String> {
                const COUNT: usize = [$(stringify!($name)),*].len();
                let mut found = [std::ptr::null(); COUNT];
                super::find_all(concat!($(stringify!($name), "\0"),*), &mut found, find)?;
                // SAFETY: the table has nothing but these functions, in this order, and none of them is null. They have the types that the
                // registry says.
                Ok(unsafe { std::mem::transmute::<[*const c_void; COUNT], Self>(found) })
            }
        }
    )*};
}

// Behind the macros, which it uses.
mod names;

/// Finds the functions with these names, each of which ends with a zero byte.
fn find_all(
    names: &str,
    found: &mut [*const c_void],
    find: &mut dyn FnMut(&CStr) -> *const c_void,
) -> Result<(), String> {
    let mut rest = names.as_bytes();
    for to in found {
        let name = CStr::from_bytes_until_nul(rest).unwrap_or_default();
        *to = find(name);
        if to.is_null() {
            return Err(name.to_string_lossy().into_owned() + " is missing");
        }
        rest = &rest[name.count_bytes() + 1..];
    }
    Ok(())
}
