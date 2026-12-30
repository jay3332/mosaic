//! Whose signs are on a gamepad.

use crate::Kind;

/// The numbers that makers have for USB and Bluetooth.
pub(crate) const MICROSOFT: u16 = 0x045e;
pub(crate) const SONY: u16 = 0x054c;
pub(crate) const NINTENDO: u16 = 0x057e;

/// By the number of the maker, or else by the name: many makers build gamepads that are like those of the three.
pub(crate) fn kind_of(maker: u16, name: &str) -> Kind {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    match maker {
        MICROSOFT => Kind::Xbox,
        SONY => Kind::PlayStation,
        NINTENDO => Kind::Nintendo,
        _ if has(&["xbox", "x-box"]) => Kind::Xbox,
        _ if has(&["playstation", "dualshock", "dualsense"]) => Kind::PlayStation,
        _ if has(&["nintendo", "switch", "joy-con"]) => Kind::Nintendo,
        _ => Kind::Other,
    }
}
