//! Things in space. A program that shows none, and reads no models, has nothing of this.

use std::cell::RefCell;

use mosaic_scene::Value;

use crate::abi::{List, TextRef};
use crate::core::give_new;
use crate::nodes::Number;
use crate::runtime::{Main, with};
use crate::scene_api::set;

/// What the program has given for the next [`mos_set_numbers`].
static NUMBERS: Main<RefCell<Vec<f32>>> = Main::new(RefCell::new(Vec::new()));

/// The program is about to make a scene.
#[unsafe(no_mangle)]
pub extern "C" fn mos_space_use() {
    with(|rt| {
        // Where somebody looks, another thread can paint.
        rt.space = Some(match cfg!(any(feature = "desktop", feature = "embed")) {
            #[cfg(feature = "gpu")]
            true => || Box::new(mosaic_space::Space::beside_with_card()),
            #[cfg(not(feature = "gpu"))]
            true => || Box::new(mosaic_space::Space::beside()),
            false => || Box::new(mosaic_space::Space::new()),
        });
    });
}

/// One more number of a value.
#[unsafe(no_mangle)]
pub extern "C" fn mos_number(value: f32) {
    NUMBERS.borrow_mut().push(value);
}

/// The same for a color: red, green, blue and alpha.
#[unsafe(no_mangle)]
pub extern "C" fn mos_number_color(value: u32) {
    let parts = value.to_be_bytes();
    NUMBERS
        .borrow_mut()
        .extend(parts.map(|part| f32::from(part) / 255.0));
}

/// Sets a slot to the numbers that were given since the last time.
#[unsafe(no_mangle)]
pub extern "C" fn mos_set_numbers(node: Number, slot: u32) {
    let numbers = {
        let mut given = NUMBERS.borrow_mut();
        let numbers = given.as_slice().into();
        given.clear();
        numbers
    };
    set(node, slot, Value::Numbers(numbers));
}

/// What is in the file of a model, as JSON.
///
/// # Safety
/// `data` is a list of bytes of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_about_model(data: *const List<u8>) -> TextRef {
    // SAFETY: the caller promises it.
    give_new(&mosaic_space::about(unsafe { List::items(data) }))
}
