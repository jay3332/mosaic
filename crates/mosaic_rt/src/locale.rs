//! Texts in the language of somebody: what `std/core/locale.mos` and `dates.mos` call. [`mosaic_locale`] writes them.
//!
//! Each function gets the tables of the program's languages, a text which is a constant of the program. They are taken apart when they
//! are needed for the first time. A program that calls none of these functions has no tables, and the linker leaves all of this out.

use std::cell::RefCell;
use std::ffi::c_char;
use std::rc::Rc;

use mosaic_locale::{Languages, Locale};

use crate::abi::{List, STATIC, TextRef, borrow};

unsafe extern "C" {
    fn mos_str_utf8(text: *const c_char, bytes: usize) -> TextRef;
}

thread_local! {
    /// The languages by the texts that they were made from. A finished program has one text, and one that is being written has one for each
    /// of its C files.
    static KNOWN: RefCell<Vec<(TextRef, Rc<Languages>)>> = const { RefCell::new(Vec::new()) };
}

/// The languages of the program.
///
/// # Safety
/// `text` is a string that is a constant of the program.
unsafe fn languages(text: TextRef) -> Rc<Languages> {
    KNOWN.with_borrow_mut(|known| {
        if let Some((_, languages)) = known.iter().find(|(from, _)| *from == text) {
            return languages.clone();
        }
        // SAFETY: the caller promises a string, and constants stay as long as the program runs.
        let languages: &'static str = unsafe {
            debug_assert!(text.is_null() || (*text).owners == STATIC);
            borrow(text)
        };
        let languages = Rc::new(Languages::read(languages));
        known.push((text, languages.clone()));
        languages
    })
}

/// Makes a string for the program.
fn give(text: &str) -> TextRef {
    // SAFETY: the core copies as many bytes as there are.
    unsafe { mos_str_utf8(text.as_ptr().cast(), text.len()) }
}

/// Declares functions of `mosaic.h` that call the method of [`Languages`] with the same name.
macro_rules! functions {
    ($($(#[$about:meta])* $c:ident = $name:ident($($arg:ident: $ty:tt),*) -> $ret:tt;)*) => {$(
        $(#[$about])*
        ///
        /// # Safety
        /// All strings belong to the program, and `languages` is one of its constants.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $c($($arg: functions!(@type $ty),)* languages: TextRef) -> functions!(@type $ret) {
            // SAFETY: the caller promises it.
            unsafe { functions!(@give $ret self::languages(languages).$name($(functions!(@take $ty $arg)),*)) }
        }
    )*};
    (@type str) => { TextRef };
    (@type $ty:ident) => { $ty };
    (@take str $value:expr) => { borrow($value) };
    (@take $ty:ident $value:expr) => { $value };
    (@give str $value:expr) => { give(&$value) };
    (@give $ty:ident $value:expr) => { $value };
}

functions! {
    /// The tag of the nearest locale that the program has.
    mos_locale_tag = locale_tag(wanted: str) -> str;
    /// What a language is called by those who speak it.
    mos_locale_name = locale_name(tag: str) -> str;
    /// Whether it is written from right to left.
    mos_locale_right_to_left = locale_right_to_left(tag: str) -> bool;
    /// Whether hours go to 24.
    mos_locale_has_24_hours = locale_has_24_hours(tag: str) -> bool;
    /// The day with which weeks begin, from Monday, 0.
    mos_locale_first_weekday = locale_first_weekday(tag: str) -> i32;
    /// Whether people have this day off.
    mos_locale_is_weekend = locale_is_weekend(weekday: i32, tag: str) -> bool;
    /// `1,234.5`
    mos_number_text = number_text(number: str, tag: str) -> str;
    /// `12%`, of 0.12
    mos_percent_text = percent_text(part: str, tag: str) -> str;
    /// `1.2M`
    mos_compact_text = compact_text(number: str, tag: str) -> str;
    /// `€12.50`
    mos_money_text = money_text(number: str, currency: str, tag: str) -> str;
    /// `5 km`
    mos_unit_text = unit_text(number: str, unit: str, length: i32, tag: str) -> str;
    /// `1 hr, 30 min`
    mos_duration_text = duration_text(ms: f64, units: i32, length: i32, tag: str) -> str;
    /// `Dec 24, 2026`
    mos_date_text = date_text(year: i32, month: i32, day: i32, style: i32, tag: str) -> str;
    /// `Dec 24 – 26, 2026`
    mos_dates_text = dates_text(
        year: i32, month: i32, day: i32, to_year: i32, to_month: i32, to_day: i32, style: i32, tag: str
    ) -> str;
    /// `6:05 PM`
    mos_time_text = time_text(hour: i32, minute: i32, second: i32, seconds: bool, tag: str) -> str;
    /// `6:05 – 7:30 PM`
    mos_times_text = times_text(hour: i32, minute: i32, to_hour: i32, to_minute: i32, tag: str) -> str;
    /// `Dec 24, 2026, 6:05 PM`
    mos_moment_text = moment_text(
        year: i32, month: i32, day: i32, hour: i32, minute: i32, style: i32, tag: str
    ) -> str;
    /// `Thursday`
    mos_weekday_text = weekday_text(weekday: i32, length: i32, tag: str) -> str;
    /// `December`
    mos_month_text = month_text(month: i32, length: i32, tag: str) -> str;
    /// `3 hours ago`
    mos_ago_text = ago_text(
        seconds: f64, year: i32, month: i32, day: i32, now_year: i32, now_month: i32, now_day: i32, length: i32, tag: str
    ) -> str;
    /// `yesterday`
    mos_days_ago_text = days_ago_text(
        year: i32, month: i32, day: i32, now_year: i32, now_month: i32, now_day: i32, length: i32, tag: str
    ) -> str;
}

/// `A, B, and C`
///
/// # Safety
/// `items` is a list of strings of the program, `tag` a string, and `languages` one of its constants.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_list_text(
    items: *const List<TextRef>,
    is_or: bool,
    tag: TextRef,
    languages: TextRef,
) -> TextRef {
    // SAFETY: the caller promises it.
    unsafe {
        let items = List::items(items).iter().map(|item| borrow(*item));
        let items: Vec<&str> = items.collect();
        give(&self::languages(languages).list_text(&items, is_or, borrow(tag)))
    }
}

/// What somebody types as a number, in the plain form. Null if it isn't one.
///
/// # Safety
/// `text` and `tag` are strings of the program, and `languages` is one of its constants.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_read_number(
    text: TextRef,
    tag: TextRef,
    languages: TextRef,
) -> TextRef {
    // SAFETY: the caller promises it.
    let number = unsafe { self::languages(languages).read_number(borrow(text), borrow(tag)) };
    number.map_or(std::ptr::null_mut(), |number| give(&number))
}

/// A number as decimal text with at most so many digits after the point.
#[unsafe(no_mangle)]
pub extern "C" fn mos_decimal(value: f64, digits: i32) -> TextRef {
    give(&mosaic_locale::decimal(value, digits))
}

/// How many digits after the point prices in a currency have.
///
/// # Safety
/// `currency` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_money_digits(currency: TextRef) -> i32 {
    // SAFETY: the caller promises it.
    Locale::money_digits(unsafe { borrow(currency) }) as i32
}

/// How many milliseconds the clocks of a place such as `Europe/Vienna` are ahead of UTC at a moment. NAN if the system doesn't know the place.
///
/// # Safety
/// `zone` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_zone_offset(zone: TextRef, at: f64) -> f64 {
    // SAFETY: the caller promises it.
    let zone = unsafe { borrow(zone) };
    #[cfg(all(target_family = "wasm", feature = "runtime"))]
    return crate::front::web::zone_offset(zone, at);
    #[cfg(not(all(target_family = "wasm", feature = "runtime")))]
    mosaic_locale::zones::offset(zone, at).unwrap_or(f64::NAN)
}

/// The tag of the locale that somebody has set in the system, or of the nearest one that the program has.
///
/// # Safety
/// `languages` is a string that is a constant of the program.
#[cfg(feature = "runtime")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_locale_here(languages: TextRef) -> TextRef {
    let wanted = crate::runtime::with(|rt| rt.language.clone());
    // SAFETY: the caller promises it.
    give(&unsafe { self::languages(languages) }.choose(&[&wanted]))
}
