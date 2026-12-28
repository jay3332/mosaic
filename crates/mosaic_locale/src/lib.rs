//! Numbers, dates, plural and lists as people write them in their language.
//!
//! A program has [`Languages`] with a table for each, with the parts that it uses. [`data`] makes them from Unicode's CLDR while the
//! program is built. The same table gives the same text on every system, and `locale.js` of `mosaic_js` reads it in browsers. The
//! README describes its form.
//!
//! Numbers come in as decimal text, such as `-1234.5`: the caller has it already, and there is no doubt about rounding.

// Only the functions of Windows need it.
#![deny(unsafe_code)]

mod choose;
mod date;
mod number;
mod plural;
mod program;
mod region;
mod table;
mod words;
pub mod zones;

#[cfg(feature = "data")]
pub mod compile;
#[cfg(feature = "data")]
pub mod data;
#[cfg(feature = "files")]
pub mod files;

pub use choose::{Choice, choose};
pub use date::{Date, DateStyle, Time};
pub use number::{fixed, shorten};
pub use plural::Form;
pub use program::{Languages, decimal};
pub use region::Weekday;
pub use table::Locale;
pub use words::{Join, TimeUnit, Width};
