//! Letters and colors: the same functions that the compiler uses for constants.

use mosaic_ir::const_intrinsics as same;
use mosaic_text::count_cells;
use mosaic_text::unicode::{Graphemes, Props};

use crate::abi::{List, TextRef};
use crate::core::{borrow, give_list, give_new};

/// `text.upper`
///
/// # Safety
/// `s` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_unicode_upper(s: TextRef) -> TextRef {
    // SAFETY: the caller promises it.
    give_new(&same::upper(unsafe { borrow(s) }))
}

/// `text.lower`
///
/// # Safety
/// `s` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_unicode_lower(s: TextRef) -> TextRef {
    // SAFETY: the caller promises it.
    give_new(&same::lower(unsafe { borrow(s) }))
}

/// `text.graphemes`: what people see as one letter.
///
/// # Safety
/// `s` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_unicode_graphemes(s: TextRef) -> *mut List<TextRef> {
    // SAFETY: the caller promises it.
    let text = unsafe { borrow(s) };
    let all: Vec<TextRef> = clusters(text).map(give_new).collect();
    give_list(all.into_iter())
}

/// `text.cells`: how many cells of a terminal it takes.
///
/// # Safety
/// `s` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_unicode_cells(s: TextRef) -> i32 {
    // SAFETY: the caller promises it.
    count_cells(unsafe { borrow(s) }) as i32
}

fn clusters(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let mut rules = Graphemes::new();
        let mut starts = rest
            .char_indices()
            .filter(|(_, ch)| rules.starts_cluster(Props::of(*ch)));
        starts.next()?;
        let end = starts.next().map_or(rest.len(), |(at, _)| at);
        let (cluster, after) = rest.split_at(end);
        rest = after;
        Some(cluster)
    })
}

/// `char.is_letter`
#[unsafe(no_mangle)]
pub extern "C" fn mos_unicode_is_letter(c: u32) -> bool {
    char::from_u32(c).is_some_and(same::is_letter)
}

/// `oklch`
#[unsafe(no_mangle)]
pub extern "C" fn mos_oklch(lightness: f64, chroma: f64, hue: f64, alpha: f64) -> u32 {
    same::oklch(lightness, chroma, hue, alpha)
}

/// `color.lightness`
#[unsafe(no_mangle)]
pub extern "C" fn mos_color_lightness(c: u32) -> f64 {
    same::lightness(c)
}

/// `color.chroma`
#[unsafe(no_mangle)]
pub extern "C" fn mos_color_chroma(c: u32) -> f64 {
    same::chroma(c)
}

/// `color.hue`
#[unsafe(no_mangle)]
pub extern "C" fn mos_color_hue(c: u32) -> f64 {
    same::hue(c)
}

/// `color.covered`
#[unsafe(no_mangle)]
pub extern "C" fn mos_color_covered(c: u32, top: u32) -> u32 {
    same::covered(c, top)
}

/// `color.mix`
#[unsafe(no_mangle)]
pub extern "C" fn mos_color_mix(c: u32, other: u32, amount: f64) -> u32 {
    same::mix(c, other, amount)
}

/// `color.contrast`
#[unsafe(no_mangle)]
pub extern "C" fn mos_color_contrast(c: u32, other: u32) -> f64 {
    same::contrast(c, other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_people_see_as_one_letter() {
        let text = "e\u{301}👩‍👩‍👧🇩🇪x";
        let all: Vec<&str> = clusters(text).collect();
        assert_eq!(all, ["e\u{301}", "👩‍👩‍👧", "🇩🇪", "x"]);
        assert_eq!(clusters("").count(), 0);
    }
}
