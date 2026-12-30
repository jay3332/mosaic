//! What the runtime's files about letters need: ways to give texts and lists to a program.

use std::ffi::c_char;

pub use crate::abi::borrow;
use crate::abi::{List, TextRef};

unsafe extern "C" {
    fn mos_str_utf8(text: *const c_char, bytes: usize) -> TextRef;
    fn mos_list_new(room: u32, item_size: u32) -> *mut List<u8>;
}

/// Makes a text for the program.
pub fn give_new(text: &str) -> TextRef {
    // SAFETY: it is UTF-8 of this length.
    unsafe { mos_str_utf8(text.as_ptr().cast(), text.len()) }
}

/// Makes a list for the program.
pub fn give_list<T>(items: impl ExactSizeIterator<Item = T>) -> *mut List<T> {
    let count = items.len();
    // SAFETY: the list has room for all items. An empty one is the core's and stays as it is.
    unsafe {
        let list = mos_list_new(count as u32, size_of::<T>() as u32).cast::<List<T>>();
        if count > 0 {
            let at = (&raw mut (*list).at).cast::<T>();
            items
                .enumerate()
                .for_each(|(i, item)| at.add(i).write(item));
            (*list).count = count as u32;
        }
        list
    }
}
