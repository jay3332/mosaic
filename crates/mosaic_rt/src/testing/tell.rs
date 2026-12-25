//! Texts of values, for what `expect` says when it isn't true. They are those of `mosaic_interp/src/value/show.rs`.

use std::ffi::c_char;

use mosaic_ir::Dim;
use mosaic_ir::const_intrinsics as c;

use crate::abi::{TextRef, c_text};
use crate::core::{borrow, give_new, take};

/// Longer texts help nobody.
const MOST: usize = 2000;

/// # Safety
/// There is a string of the program at `to`, which owns it.
unsafe fn add(to: *mut TextRef, more: &str) {
    // SAFETY: the caller promises it.
    unsafe {
        let before = take(*to);
        *to = give_new(&format!("{}{more}", before.as_str()));
    }
}

macro_rules! tell {
    ($($(#[$doc:meta])* $name:ident($value:ident: $ty:ty) = $text:expr;)*) => { $(
        $(#[$doc])*
        ///
        /// # Safety
        /// There is a string of the program at `to`, and `$value` is one of its values.
        #[unsafe(no_mangle)]
        pub(crate) unsafe extern "C" fn $name(to: *mut TextRef, $value: $ty) {
            let text = $text;
            // SAFETY: the caller promises it.
            unsafe { add(to, text.as_ref()) }
        }
    )* };
}

tell! {
    /// A text of the program itself.
    // SAFETY: the caller promises a C string.
    mos_tell(value: *const c_char) = unsafe { c_text(value) };
    /// A string as it is.
    // SAFETY: the caller promises a string.
    mos_tell_text(value: TextRef) = unsafe { borrow(value) };
    /// An integer.
    mos_tell_int(value: i64) = value.to_string();
    /// An unsigned integer.
    mos_tell_uint(value: u64) = value.to_string();
    /// A number with a fraction.
    mos_tell_float(value: f64) = c::float_to_string(value);
    /// A character in quotes.
    mos_tell_char(value: u32) = format!("{:?}", char::from_u32(value).unwrap_or('\u{fffd}'));
    /// A string in quotes.
    // SAFETY: the caller promises a string.
    mos_tell_str(value: TextRef) = format!("{:?}", unsafe { borrow(value) });
    /// A color.
    mos_tell_color(value: u32) = c::color_hex(value);
}

/// A number with a unit.
///
/// # Safety
/// There is a string of the program at `to`.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_tell_dimension(to: *mut TextRef, dimension: u32, value: f64) {
    const ALL: [Dim; 6] = [
        Dim::Px,
        Dim::Fr,
        Dim::Deg,
        Dim::Duration,
        Dim::Bytes,
        Dim::Ratio,
    ];
    let text = c::dimension_to_string(ALL[dimension as usize], value);
    // SAFETY: the caller promises it.
    unsafe { add(to, &text) }
}

/// Before each item of a collection. False when there is a lot already.
///
/// # Safety
/// There is a string of the program at `to`, and a number at `count`.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_tell_next(to: *mut TextRef, count: *mut u32) -> bool {
    // SAFETY: the caller promises it.
    unsafe {
        if *count > 0 {
            add(to, ", ");
        }
        *count += 1;
        let is_enough = borrow(*to).len() > MOST;
        if is_enough {
            add(to, "…");
        }
        !is_enough
    }
}
